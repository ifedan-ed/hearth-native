package com.danvics.hearth

import com.danvics.hearth.shared.R as SharedR
import android.app.Activity
import android.content.Context
import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.app.MainActivity
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * No server yet (a launch naming none, no server kept): the Server screen,
 * empty; an address where nothing answers refused in place; the
 * stand-in's address kept, and sign-in then offers it in its own field.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ServerScreenTest {
    @get:Rule val compose = createEmptyComposeRule()

    // Correcting the address can bring the keyboard back. Wait for
    // Continue to settle above it and tap the button just once.
    private fun continueAboveKeyboard(scenario: ActivityScenario<MainActivity>) {
        val button = compose.onNodeWithTag("server-continue")
        val ime = WindowInsetsCompat.Type.ime()
        var lastTop: Float? = null
        compose.waitUntil(Flows.WAIT) {
            var keyboardTop = 0
            scenario.onActivity { activity ->
                val view = activity.window.decorView
                val insets = ViewCompat.getRootWindowInsets(view)
                if (insets != null && insets.isVisible(ime)) keyboardTop = view.height - insets.getInsets(ime).bottom
            }
            if (keyboardTop <= 0) return@waitUntil false
            val node = button.performScrollTo().fetchSemanticsNode()
            val bounds = node.boundsInWindow
            val shown = node.size.height > 0 && bounds.height >= node.size.height - 1f && bounds.bottom <= keyboardTop + 1f
            val still = shown && lastTop == bounds.top
            lastTop = if (shown) bounds.top else null
            still
        }
        button.assertIsDisplayed().assertIsEnabled().performClick()
    }

    @Test
    fun theServerIsTypedCheckedAndKept() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        Device.signedOut()
        ctx.getSharedPreferences("server", Context.MODE_PRIVATE).edit().clear().commit()
        ctx.getSharedPreferences("hearth-test-origin", Context.MODE_PRIVATE).edit().clear().commit()
        ActivityScenario.launch<MainActivity>(Intent(ctx, MainActivity::class.java)).use { scenario ->
            compose.until("server-continue")
            Device.shot("server-empty")
            compose.onNodeWithTag("server").performTextInput("http://127.0.0.1:1")
            // The first tap can fall in the moving keyboard inset. Exercise Go
            // on the address and then the button on the corrected form.
            compose.onNodeWithTag("server-continue").assertIsEnabled()
            compose.onNodeWithTag("server").performImeAction()
            compose.waitUntilExactlyOneExists(hasText(ctx.getString(SharedR.string.server_unreachable)), 30_000)
            Device.shot("server-unreachable")
            compose.onNodeWithTag("server").performScrollTo().performClick().performTextReplacement(Device.origin)
            continueAboveKeyboard(scenario)
            compose.until("login")
            assertTrue(compose.onAllNodes(hasTestTag("server") and hasText(Device.origin.removePrefix("https://"), substring = true)).fetchSemanticsNodes().isNotEmpty())
            Device.shot("server-signin")
            // Next must stay on a bad address and move to the account
            // when the person keeps the server they just checked.
            val address = compose.onNodeWithTag("server")
            address.performScrollTo().performClick().performTextReplacement("no address")
            address.performImeAction()
            compose.onNode(hasText(ctx.getString(SharedR.string.not_an_address))).assertExists()
            address.assertIsFocused().performTextReplacement(Device.origin)
            address.performImeAction()
            compose.onNodeWithTag("login").assertIsFocused()
            compose.password("demo", "demo")
            compose.until("home")
        }
        // The server typed is the one kept; the other tests name theirs.
        ctx.getSharedPreferences("server", Context.MODE_PRIVATE).edit().clear().commit()
    }

    /** Links opened while no server is chosen: a second one closed the
     *  app, and the first was forgotten once the server was. */
    @Test
    fun aLinkOpenedBeforeTheServerIsKept() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val ctx = instrumentation.targetContext
        Device.signedOut()
        ctx.getSharedPreferences("server", Context.MODE_PRIVATE).edit().clear().commit()
        ctx.getSharedPreferences("hearth-test-origin", Context.MODE_PRIVATE).edit().clear().commit()
        val link = { token: String -> Intent(ctx, MainActivity::class.java).setAction(Intent.ACTION_VIEW).setData(android.net.Uri.parse(Device.origin + "/s/" + token)) }
        val scenario = ActivityScenario.launch<MainActivity>(link("AbC123"))
        try {
            compose.until("server-continue")
            scenario.onActivity { instrumentation.callActivityOnNewIntent(it, link("DeF456")) }
            compose.onNodeWithTag("server").performTextInput(Device.origin)
            continueAboveKeyboard(scenario)
            compose.until("share-page")
        } finally {
            // Closed here: the scenario knows its activity by the intent it
            // began with, so the one made again under the second link's is a
            // stranger to it, and its own close waits for it in vain.
            val stages = ActivityLifecycleMonitorRegistry.getInstance()
            val open = mutableListOf<Activity>()
            instrumentation.runOnMainSync {
                open += stages.getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>()
                open.forEach { it.finish() }
            }
            compose.waitUntil(Flows.WAIT) {
                var closed = false
                instrumentation.runOnMainSync { closed = open.all { stages.getLifecycleStageOf(it) == Stage.DESTROYED } }
                closed
            }
        }
    }
}
