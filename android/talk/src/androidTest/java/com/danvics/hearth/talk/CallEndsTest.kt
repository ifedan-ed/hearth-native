package com.danvics.hearth.talk

import android.app.ActivityManager
import android.app.Notification
import android.app.NotificationManager
import android.content.Intent
import android.telecom.Connection
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import com.danvics.hearth.talk.model.CallInvite
import com.danvics.hearth.talk.platform.CallService
import com.danvics.hearth.talk.platform.Calls
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * How calls end and ring, over the sample chats and the phone's own call
 * handling: an ended call never places another, whatever is touched next
 * (a phone, 2026-12-22: 1.4 s after End the same person was called
 * again); a hang-up is never kept for a later call; a ring rings until it
 * is taken; nobody's call goes by without a word.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class CallEndsTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val ctx get() = instrumentation.targetContext
    private val shade get() = checkNotNull(ctx.getSystemService(NotificationManager::class.java))

    private fun onCall() = compose.onAllNodesWithTag("call").fetchSemanticsNodes().isNotEmpty()

    /** Where the node tagged [tag] is on the screen. */
    private fun place(tag: String) = compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInWindow.center

    private fun main(block: () -> Unit) = instrumentation.runOnMainSync(block)

    private fun waitMs(ms: Long) {
        val until = System.currentTimeMillis() + ms
        compose.waitUntil(ms + 5_000) { System.currentTimeMillis() >= until }
    }

    /** No call on the screen or in the system for ten seconds. */
    private fun nothingDials() {
        val until = System.currentTimeMillis() + 10_000
        while (System.currentTimeMillis() < until) {
            assertTrue("a call started by itself", !onCall())
            assertNull("the system holds a call", Calls.connection.value)
            waitMs(250)
        }
    }

    private fun openAda() {
        compose.until("pinned:Ada Okafor")
        compose.onNodeWithTag("pinned:Ada Okafor").performClick()
        compose.until("voice-call")
    }

    private fun callAda() {
        compose.onNodeWithTag("voice-call").performClick()
        compose.until("call")
        compose.waitUntil(20_000) { Calls.connection.value != null }
    }

    private fun incoming(call: Long, room: Long, name: String) {
        main { Calls.incoming(ctx, CallInvite(callId = call, roomId = room, callerId = 2, callerName = name, video = false)) }
    }

    private fun ringing(call: Long) = compose.waitUntil(20_000) {
        Calls.connection.value?.let { it.callId == call && it.state == Connection.STATE_RINGING } == true
    }

    /** The notifications Talk shows now, by their first line and text. */
    private fun shown() = shade.activeNotifications.map {
        "${it.notification.extras.getCharSequence(Notification.EXTRA_TITLE)}: ${it.notification.extras.getCharSequence(Notification.EXTRA_TEXT)}"
    }

    /** The call's screen lies over the chat's call button; a cheek, or the
     *  thumb that pressed End, still touches the glass as it goes. */
    @Test
    fun aTouchAfterEndNeverCallsBack() {
        Shots.samples().use { Shots.guard("end-touch") {
            openAda()
            val button = place("voice-call")
            for (after in listOf(150L, 700L, 1_400L)) {
                callAda()
                waitMs(1_000)
                Allowing.clear(device)
                compose.onNodeWithTag("call-end").performClick()
                compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
                waitMs(after)
                device.click(button.x.toInt(), button.y.toInt())
                assertTrue("the touch did not reach Talk", !Allowing.covered(device))
                nothingDials()
            }
            // Touched again and again, longer than any one rest lasts.
            callAda()
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
            Allowing.clear(device)
            val until = System.currentTimeMillis() + 8_000
            while (System.currentTimeMillis() < until) {
                device.click(button.x.toInt(), button.y.toInt())
                waitMs(400)
                assertTrue("a call started by a touch after End", !onCall())
            }
            nothingDials()
            // The same touch a while later is meant, and calls: what the
            // touches above landed on is the button.
            Allowing.clear(device)
            device.click(button.x.toInt(), button.y.toInt())
            compose.until("call")
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
        } }
    }

    /** End pressed three times quickly, over Calls with its rows' buttons. */
    @Test
    fun endPressedAgainCallsNobody() {
        Shots.samples().use { Shots.guard("end-again") {
            compose.until("nav:Calls")
            compose.onNodeWithTag("nav:Calls").performClick()
            compose.until("calls")
            val row = compose.onAllNodes(androidx.compose.ui.test.hasContentDescription("Call"))
            row[0].performClick()
            compose.until("call")
            waitMs(1_000)
            val end = place("call-end")
            Allowing.clear(device)
            repeat(3) {
                device.click(end.x.toInt(), end.y.toInt())
                waitMs(300)
            }
            nothingDials()
        } }
    }

    /** Hung up from the notification, the screen made anew after. */
    @Test
    fun aHangUpFromOutsideStartsNothing() {
        Shots.samples().use { scenario -> Shots.guard("end-outside") {
            openAda()
            callAda()
            ctx.startService(Intent(ctx, CallService::class.java).setAction(CallService.HANG_UP))
            compose.waitUntilDoesNotExist(hasTestTag("call"), 10_000)
            scenario.recreate()
            compose.until("chat")
            nothingDials()
        } }
    }

    /** A hang-up with no call to end is not kept for the next one. */
    @Test
    fun aLateHangUpDoesNotEndTheNextCall() {
        Shots.samples().use { Shots.guard("end-late") {
            openAda()
            ctx.startService(Intent(ctx, CallService::class.java).setAction(CallService.HANG_UP))
            waitMs(1_000)
            callAda()
            waitMs(4_000)
            assertTrue("the old hang-up ended the new call", onCall())
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
        } }
    }

    /** Talk swiped away from Recents in a call: hung up, nothing left in the
     *  notifications, and the next caller rings. */
    @Test
    fun swipedAwayInACallLeavesNothingBehind() {
        Shots.samples()
        openAda()
        callAda()
        compose.waitUntil(10_000) { shade.activeNotifications.any { it.id == Calls.ONGOING_ID } }
        checkNotNull(ctx.getSystemService(ActivityManager::class.java)).appTasks.forEach { it.finishAndRemoveTask() }
        val until = System.currentTimeMillis() + 10_000
        while (System.currentTimeMillis() < until && (Calls.connection.value != null || shade.activeNotifications.any { it.id == Calls.ONGOING_ID })) Thread.sleep(200)
        assertNull("the system still holds the call", Calls.connection.value)
        assertTrue("the call's notification stays", shade.activeNotifications.none { it.id == Calls.ONGOING_ID })
        incoming(901, 2, "Ada Okafor")
        while (System.currentTimeMillis() < until + 20_000 && Calls.connection.value?.state != Connection.STATE_RINGING) Thread.sleep(200)
        assertEquals("the next call rings", Connection.STATE_RINGING, Calls.connection.value?.state)
        main { Calls.ringStopped(ctx, 901, answered = true) }
    }

    /** A ring rings: the ringtone and the vibration, over and over. */
    @Test
    fun aRingRingsUntilItIsTaken() {
        Shots.samples().use { Shots.guard("ring-sound") {
            compose.until("row:Grace Bello")
            incoming(902, 2, "Ada Okafor")
            ringing(902)
            compose.waitUntil(10_000) { shade.activeNotifications.any { it.notification.channelId == Calls.CHANNEL_RING } }
            val posted = shade.activeNotifications.first { it.notification.channelId == Calls.CHANNEL_RING }.notification
            val channel = shade.getNotificationChannel(Calls.CHANNEL_RING)
            assertEquals(android.media.AudioAttributes.USAGE_NOTIFICATION_RINGTONE, channel.audioAttributes?.usage)
            assertNotNull(channel.sound)
            assertTrue("vibrates", channel.shouldVibrate())
            assertTrue("again and again", posted.flags and Notification.FLAG_INSISTENT != 0)
            assertNotNull("a tap opens the call", posted.contentIntent)
            Shots.shot("ring-shade")
            // Its tap: the ringing call in the app, answered there.
            posted.contentIntent.send()
            compose.until("ring")
            Shots.shot("ring-open")
            compose.onNodeWithTag("ring-answer").performClick()
            compose.until("call")
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
            // Behind it, the caller's chat.
            compose.until("chat")
        } }
    }

    /** Answered on a headset, a watch or in the car: Hearth's word that it
     *  was answered (this phone's own answer) does not end it. */
    @Test
    fun answeredOnAHeadsetItStays() {
        Shots.samples().use { Shots.guard("ring-headset") {
            compose.until("row:Grace Bello")
            incoming(903, 2, "Ada Okafor")
            ringing(903)
            val c = checkNotNull(Calls.connection.value)
            // Hearth's word comes while the call still connects.
            main {
                c.onAnswer()
                Calls.ringStopped(ctx, 903, answered = true)
            }
            assertEquals("the phone's own answer ended the call", Connection.STATE_ACTIVE, c.state)
            compose.until("call")
            waitMs(2_000)
            assertTrue(onCall())
            assertEquals(Connection.STATE_ACTIVE, c.state)
            // An ordinary phone call puts it on hold; Resume takes it back.
            main { c.onHold() }
            compose.waitUntilAtLeastOneExists(hasText("On hold"), 5_000)
            Shots.shot("call-held")
            compose.onNodeWithTag("call-resume").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call-resume"), 5_000)
            assertEquals(Connection.STATE_ACTIVE, c.state)
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
        } }
    }

    /** A call nobody took, and one that came during another, are told of. */
    @Test
    fun aMissedCallIsToldOf() {
        shade.cancelAll()
        Shots.samples().use { Shots.guard("missed") {
            openAda()
            incoming(904, 4, "Grace Bello")
            ringing(904)
            main { Calls.ringStopped(ctx, 904, answered = false) }
            compose.waitUntil(5_000) { "Grace Bello: Missed call" in shown() }
            assertNull(Calls.connection.value)
            // The same call's second word (the push after the live stream).
            incoming(904, 4, "Grace Bello")
            waitMs(2_000)
            assertNull("rang again", Calls.connection.value)

            callAda()
            incoming(905, 3, "Sam Adeyemi")
            compose.waitUntil(5_000) { "Sam Adeyemi: Missed call" in shown() }
            assertTrue("the call goes on", onCall())
            Shots.shot("missed")
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
            // Its tap opens that chat.
            shade.activeNotifications.first { it.notification.extras.getCharSequence(Notification.EXTRA_TITLE) == "Grace Bello" }.notification.contentIntent.send()
            compose.waitUntil(10_000) { com.danvics.hearth.talk.platform.ChatNotifications.onScreen == 4L }
        } }
        shade.cancelAll()
    }
}
