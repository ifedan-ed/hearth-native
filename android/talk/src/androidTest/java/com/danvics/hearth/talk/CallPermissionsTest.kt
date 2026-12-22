package com.danvics.hearth.talk

import android.Manifest
import android.content.pm.PackageManager
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import com.danvics.hearth.talk.model.CallInvite
import com.danvics.hearth.talk.platform.Calls
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Calls on a phone that never allowed Talk the microphone and the camera
 * (every other flow has them granted beforehand, which hid that a call never
 * asked). Not in the suite's own runs: the lane takes the permissions away
 * before each test (talk_permissions in ci/lanes/android.sh), and for the
 * refused ones has Android not ask again.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class CallPermissionsTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val ctx get() = instrumentation.targetContext

    private fun held(permission: String) = ctx.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun none() {
        for (p in listOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA, Manifest.permission.POST_NOTIFICATIONS)) {
            assertTrue("$p was granted beforehand", !held(p))
        }
    }

    private fun openAda() {
        compose.until("pinned:Ada Okafor")
        compose.onNodeWithTag("pinned:Ada Okafor").performClick()
        compose.until("voice-call")
    }

    /** A button of the call's drawn on or off (the microphone's is on, white,
     *  while muted). */
    private fun state(tag: String, says: String) = compose.waitUntilAtLeastOneExists(hasTestTag(tag) and hasStateDescription(says), 10_000)

    /** The call's screen drawn, which asks. Under the test rule it is drawn
     *  only while the test waits on it; the question over it ends the wait. */
    private fun drawn() {
        runCatching { compose.until("call") }
    }

    private fun end() {
        compose.onNodeWithTag("call-end").performClick()
        compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
    }

    /** A voice call asks for the microphone and turns it on; its camera
     *  button asks for the camera and turns it on. */
    @Test
    fun aCallAsksAndTurnsThemOn() {
        none()
        Shots.samples().use { Shots.guard("ask-call") {
            openAda()
            compose.onNodeWithTag("voice-call").performClick()
            drawn()
            assertTrue("the microphone was not asked for", Allowing.asked(device))
            Shots.shot("ask-microphone")
            Allowing.allow(device)
            compose.untilBack("call")
            state("call-mic", "off")
            assertTrue(held(Manifest.permission.RECORD_AUDIO))
            compose.onNodeWithTag("call-camera").performClick()
            assertTrue("the camera was not asked for", Allowing.asked(device))
            Allowing.allow(device)
            compose.untilBack("self-view")
            Shots.shot("ask-camera-on")
            end()
        } }
    }

    /** Someone calls a phone that never allowed Talk its notifications: the
     *  ring shows all the same, and answering asks for the microphone. */
    @Test
    fun aRingShowsAndAnsweringAsks() {
        none()
        Shots.samples().use { Shots.guard("ask-answer") {
            compose.until("row:Grace Bello")
            instrumentation.runOnMainSync { Calls.incoming(ctx, CallInvite(911, 2, 2, "Ada Okafor", video = true)) }
            compose.waitUntil(20_000) { Calls.connection.value?.state == android.telecom.Connection.STATE_RINGING }
            val nm = checkNotNull(ctx.getSystemService(android.app.NotificationManager::class.java))
            compose.waitUntil(10_000) { nm.activeNotifications.any { it.notification.channelId == Calls.CHANNEL_RING } }
            Shots.shot("ask-ring")
            nm.activeNotifications.first { it.notification.channelId == Calls.CHANNEL_RING }.notification.contentIntent.send()
            compose.until("ring-answer")
            compose.onNodeWithTag("ring-answer").performClick()
            drawn()
            assertTrue("nothing was asked for", Allowing.asked(device))
            Allowing.allowAll(device)
            compose.untilBack("self-view")
            state("call-mic", "off")
            end()
        } }
    }

    /** The chat's camera button and the microphone held for a voice note ask. */
    @Test
    fun aPhotoAndAVoiceNoteAsk() {
        none()
        Shots.samples().use { Shots.guard("ask-chat") {
            openAda()
            compose.onNodeWithTag("mic").performTouchInput { down(center); up() }
            assertTrue("the microphone was not asked for", Allowing.asked(device))
            Allowing.allow(device)
            compose.untilBack("camera")
            compose.onNodeWithTag("camera").performClick()
            assertTrue("the camera was not asked for", Allowing.asked(device))
            Allowing.allow(device)
            // The phone's camera opens over Talk.
            device.wait(androidx.test.uiautomator.Until.gone(androidx.test.uiautomator.By.pkg(ctx.packageName)), 10_000)
            Shots.shot("ask-camera-app")
            repeat(3) { if (device.currentPackageName != ctx.packageName) device.pressBack() }
        } }
    }

    /** Refused for good: calls are made muted and with no camera, and go on;
     *  every button says so, with the way to the settings. */
    @Test
    fun refusedForGoodACallGoesOn() {
        none()
        Shots.samples().use { Shots.guard("refused") {
            openAda()
            for (tag in listOf("camera", "mic")) {
                if (tag == "mic") compose.onNodeWithTag(tag).performTouchInput { down(center); up() } else compose.onNodeWithTag(tag).performClick()
                compose.untilBack("app-settings")
                Shots.shot("refused-$tag")
                device.pressBack()
                compose.waitUntilDoesNotExist(hasTestTag("app-settings"), 5_000)
            }
            compose.onNodeWithTag("video-call").performClick()
            compose.untilBack("call")
            state("call-mic", "on")
            assertEquals(0, compose.onAllNodes(hasTestTag("self-view")).fetchSemanticsNodes().size)
            compose.waitUntil(15_000) {
                compose.onAllNodes(hasTestTag("call-time") and androidx.compose.ui.test.hasText(":", substring = true)).fetchSemanticsNodes().isNotEmpty()
            }
            for (tag in listOf("call-mic", "call-camera")) {
                compose.onNodeWithTag(tag).performClick()
                compose.untilBack("app-settings")
                Shots.shot("refused-$tag")
                device.pressBack()
                compose.waitUntilDoesNotExist(hasTestTag("app-settings"), 5_000)
            }
            state("call-mic", "on")
            compose.onNodeWithTag("call").assertExists()
            end()
        } }
    }
}
