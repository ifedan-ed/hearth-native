package com.danvics.hearth.talk

import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.platform.CallPush
import com.danvics.hearth.talk.platform.Calls
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Hearth's own sign-in in Hearth Talk (the shared module's screen, Talk's
 * mark) against the stand-in, then Talk over the core: the stand-in's
 * chats listed, a message sent to Ben and his answer arriving (it is
 * sealed and opened by the core both ways), Ben's call pushed to this
 * device's token and ringing from the push (CallPush), and signing out.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class TalkSignInTest {
    private companion object {
        const val PUSH_TOKEN = "talk-test-fcm-token"
    }

    @get:Rule val compose = createEmptyComposeRule()

    /** Signed out, whatever an earlier flow left (one failure never cascades). */
    @org.junit.Before fun clean() = Shots.signedOut()

    /** Whether the system's keyboard is shown (the input method service's own state). */
    private fun keyboardShown(): Boolean {
        val fd = InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommand("dumpsys input_method")
        return android.os.ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes().decodeToString() }.contains("mInputShown=true")
    }

    @Test
    fun signsInWithHearthsSignIn() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        ctx.getSharedPreferences("server", android.content.Context.MODE_PRIVATE).edit().clear().commit()
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use {
            compose.until("server-continue")
            Shots.shot("server")
        }
        ServerChoice.choose(ctx, Shots.origin)
        // A push token as Firebase would hand it: registered at the sign-in.
        CallPush.tokenChanged(ctx, PUSH_TOKEN)
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { Shots.guard("signin") {
            compose.until("login")
            Shots.shot("signin")
            compose.onNodeWithTag("login").performTextInput("demo")
            compose.onNodeWithTag("password").performTextInput("demo")
            // Sent from the keyboard, as a person does (the button can sit under it).
            compose.onNodeWithTag("password").performImeAction()
            compose.until("row:Ben Okafor")
            Shots.shot("standin-list")
            // Started again with the session kept, Talk shows its list, the
            // New chat button and the places: the search field does not
            // take the start's focus and bring the keyboard up over them
            // (the live walk's every start but the first did).
            it.recreate()
            compose.until("row:Ben Okafor")
            compose.waitForIdle()
            Thread.sleep(1_500)
            check(!keyboardShown()) { "the keyboard is up over the list after a start" }
            compose.onNodeWithTag("new-chat-button").assertIsDisplayed()
            Shots.shot("standin-list-restarted")
            compose.onNodeWithTag("row:Ben Okafor").performClick()
            compose.until("chat")
            compose.onNodeWithTag("field").performTextInput("Hello Ben")
            Shots.send(compose)
            compose.waitUntilAtLeastOneExists(androidx.compose.ui.test.hasText("Got it: Hello Ben"), 30_000)
            Shots.shot("standin-chat")

            // Ben calls: Hearth pushes the call to this device's token, and
            // the push, read by the core, rings through the system.
            Shots.post("/standin/talk/ring", """{"room":1}""")
            val log = org.json.JSONObject(Shots.post("/standin/talk/push", "{}"))
            val pushes = log.getJSONArray("pushes")
            val mine = (0 until pushes.length()).map { pushes.getJSONObject(it) }.last { it.getString("token") == PUSH_TOKEN }
            check(CallPush.received(ctx, mine.getString("payload"))) { "not a call push" }
            compose.waitUntil(20_000) { Calls.connection.value?.state == android.telecom.Connection.STATE_RINGING }
            Shots.shot("push-ring")
            Calls.connection.value?.onReject()
            if (!Shots.wide) {
                compose.onNodeWithTag("back").performClick()
            }
            compose.onNodeWithTag("nav:Settings").performClick()
            // At the largest text on a tablet Sign out is below the fold.
            compose.onNodeWithTag("settings-sign-out").performScrollTo().performClick()
            compose.waitUntilAtLeastOneExists(androidx.compose.ui.test.hasTestTag("sign-out-confirm"), 5_000)
            compose.onNodeWithTag("sign-out-confirm").performClick()
            compose.until("login")
        } }
        ctx.getSharedPreferences("server", android.content.Context.MODE_PRIVATE).edit().clear().commit()
    }
}
