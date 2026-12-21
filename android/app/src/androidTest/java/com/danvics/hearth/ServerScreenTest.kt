package com.danvics.hearth

import com.danvics.hearth.shared.R as SharedR
import android.content.Context
import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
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

    @Test
    fun theServerIsTypedCheckedAndKept() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        Device.signedOut()
        ctx.getSharedPreferences("server", Context.MODE_PRIVATE).edit().clear().commit()
        ctx.getSharedPreferences("hearth-test-origin", Context.MODE_PRIVATE).edit().clear().commit()
        ActivityScenario.launch<MainActivity>(Intent(ctx, MainActivity::class.java)).use {
            compose.until("server-continue")
            Device.shot("server-empty")
            compose.onNodeWithTag("server").performTextInput("http://127.0.0.1:1")
            // The first tap can fall in the moving keyboard inset. Exercise Go
            // on the address and then the button on the corrected form.
            compose.onNodeWithTag("server-continue").assertIsEnabled()
            compose.onNodeWithTag("server").performImeAction()
            compose.waitUntilExactlyOneExists(hasText(ctx.getString(SharedR.string.server_unreachable)), 30_000)
            Device.shot("server-unreachable")
            compose.onNodeWithTag("server").performTextReplacement(Device.origin)
            compose.onNodeWithTag("server-continue").performScrollTo().assertIsEnabled().performClick()
            compose.until("login")
            assertTrue(compose.onAllNodes(hasTestTag("server") and hasText(Device.origin.removePrefix("https://"), substring = true)).fetchSemanticsNodes().isNotEmpty())
            Device.shot("server-signin")
            compose.password("demo", "demo")
            compose.until("home")
        }
        // The server typed is the one kept; the other tests name theirs.
        ctx.getSharedPreferences("server", Context.MODE_PRIVATE).edit().clear().commit()
    }
}
