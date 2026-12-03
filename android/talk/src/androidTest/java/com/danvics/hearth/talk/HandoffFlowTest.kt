package com.danvics.hearth.talk

import android.content.Intent
import android.os.ParcelFileDescriptor
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import org.junit.Assert.assertNotNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * One sign-in for both apps (Handoff): Hearth is signed in on the device
 * (the lane runs Hearth's HandoffSide#signIn first), Talk's sign-in offers
 * Continue as, Hearth's sheet is allowed, and Talk is signed in with a
 * session of its own. Hearth then signs out (HandoffSide#signOut, run
 * from here), which ends Talk's session on Hearth: Talk's next call is
 * refused and sign-in shows again.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class HandoffFlowTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()

    /** Talk signed out, whatever an earlier flow left. */
    @org.junit.Before fun clean() = Shots.signedOut()

    @Test
    fun continueAsHearth() {
        val ctx = instrumentation.targetContext
        ServerChoice.choose(ctx, Shots.origin)
        val device = UiDevice.getInstance(instrumentation)
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { Shots.guard("handoff") {
            compose.until("continue-as")
            Shots.shot("handoff-offer")
            compose.onNodeWithTag("continue-as").performClick()
            val allow = device.wait(Until.findObject(By.text("Allow")), 20_000)
            assertNotNull("Hearth's sheet did not show", allow)
            Shots.shot("handoff-sheet")
            allow.click()
            compose.until("nav")
            Thread.sleep(2_000)
            Shots.shot("handoff-signed-in")

            // Hearth signs out: Talk's handed-off session ends with it, at
            // Talk's next call to Hearth (New chat asks for people).
            hearthSignsOut()
            // Talk's live stream may hear it first; otherwise its next call does.
            if (compose.onAllNodes(androidx.compose.ui.test.hasTestTag("new-chat-button")).fetchSemanticsNodes().isNotEmpty()) {
                runCatching { compose.onNodeWithTag("new-chat-button").performClick() }
            }
            compose.waitUntilAtLeastOneExists(androidx.compose.ui.test.hasTestTag("login"), 60_000)
            Shots.shot("handoff-signed-out")
        } }
    }

    /** Runs Hearth's HandoffSide#signOut through the device's shell. */
    private fun hearthSignsOut() {
        val cmd = "am instrument -w -e class com.danvics.hearth.HandoffSide#signOut -e hearthOrigin ${Shots.origin} " +
            "com.danvics.hearth.test/androidx.test.runner.AndroidJUnitRunner"
        val out = ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand(cmd))
            .use { it.readBytes().toString(Charsets.UTF_8) }
        check("OK (1 test)" in out) { "Hearth's sign-out: $out" }
    }
}
