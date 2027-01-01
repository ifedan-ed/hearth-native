package com.danvics.hearth.talk

import android.content.Intent
import android.net.Uri
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.lifecycle.Lifecycle
import com.danvics.hearth.talk.meet.MeetingActivity
import com.danvics.hearth.talk.meet.MeetingBrowser
import com.danvics.hearth.talk.meet.MeetingService
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A meeting's link opened in Hearth Talk (Maintainer, 2026-12-08: "Let those
 * meeting calls be possible through the app or web"), against the
 * stand-in's meeting: signed out, the visitor types a name, joins, waits
 * in the lobby until the organiser lets them in, and is in the call. A
 * screenshot of each step.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class MeetingLinkTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Test
    fun aGuestJoinsThroughTheLobby() {
        Shots.signedOut()
        Shots.post("/standin/talk/meeting", """{"reset":true}""")
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val link = Intent(Intent.ACTION_VIEW, Uri.parse("${Shots.origin}/meet/StandinMeetingToken_01"))
            .setClass(ctx, MeetingActivity::class.java)
        ActivityScenario.launch<MeetingActivity>(link).use { Shots.guard("aGuestJoinsThroughTheLobby") {
            compose.until("meeting-name")
            compose.waitUntilAtLeastOneExists(hasTestTag("meeting-title") and hasText("Weekly planning"), 10_000)
            Shots.shot("meeting-name")
            compose.onNodeWithTag("meeting-name").performTextInput("Ada Visitor")
            // The page stands in the middle of what the keyboard leaves and
            // moves up as it comes: a touch sent meanwhile missed.
            compose.untilStill("meeting-continue", quietMs = 400)
            compose.onNodeWithTag("meeting-continue").performClick()
            compose.until("meeting-join-audio")
            Shots.shot("meeting-join")
            compose.onNodeWithTag("meeting-join-audio").performClick()
            compose.until("meeting-waiting")
            Shots.shot("meeting-lobby")
            // The organiser lets everyone waiting in; the next knock enters.
            Shots.post("/standin/talk/meeting", """{"admit":true}""")
            compose.until("meeting-in-call")
            Shots.shot("meeting-call")
            compose.onNodeWithTag("meeting-chat").performClick()
            compose.until("meeting-chat-panel")
            Shots.shot("meeting-chat")
        } }
    }

    /** Behind another screen the meeting is a foreground service, which
     *  keeps its microphone; the notification's Hang up leaves the meeting
     *  and closes its screen, and the notification goes. */
    @Test
    fun aMeetingGoesOnBehindOtherApps() {
        Shots.signedOut()
        Shots.post("/standin/talk/meeting", """{"reset":true}""")
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val shade = ctx.getSystemService(android.app.NotificationManager::class.java)
        val held = { shade.activeNotifications.firstOrNull { it.id == MeetingService.ID } }
        val link = Intent(Intent.ACTION_VIEW, Uri.parse("${Shots.origin}/meet/StandinMeetingToken_01"))
            .setClass(ctx, MeetingActivity::class.java)
        ActivityScenario.launch<MeetingActivity>(link).use { scenario -> Shots.guard("aMeetingGoesOnBehindOtherApps") {
            compose.until("meeting-name")
            compose.onNodeWithTag("meeting-name").performTextInput("Ada Visitor")
            compose.untilStill("meeting-continue", quietMs = 400)
            compose.onNodeWithTag("meeting-continue").performClick()
            compose.until("meeting-join-audio")
            assertEquals("nothing is held before Join", null, held())
            compose.onNodeWithTag("meeting-join-audio").performClick()
            compose.until("meeting-waiting")
            compose.waitUntil(10_000) { held() != null }
            Shots.post("/standin/talk/meeting", """{"admit":true}""")
            compose.until("meeting-in-call")
            scenario.moveToState(Lifecycle.State.CREATED)
            val n = held()!!.notification
            assertEquals("a foreground service's", android.app.Notification.FLAG_FOREGROUND_SERVICE, n.flags and android.app.Notification.FLAG_FOREGROUND_SERVICE)
            ctx.startService(Intent(ctx, MeetingService::class.java).setAction(MeetingService.HANG_UP))
            compose.waitUntil(20_000) { scenario.state == Lifecycle.State.DESTROYED }
            compose.waitUntil(10_000) { held() == null }
        } }
    }

    /** A meeting held on plugNmeet (Maintainer, 2026-12-23: Talk showed its own
     *  Joins, which could not work): the browser has it, Talk's screen
     *  closes. */
    @Test
    fun anotherServicesMeetingGoesToTheBrowser() {
        Shots.signedOut()
        Shots.post("/standin/talk/meeting", """{"reset":true,"provider":"plugnmeet"}""")
        val opened = java.util.concurrent.CopyOnWriteArrayList<String>()
        MeetingBrowser.seam = { opened += it }
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val address = "${Shots.origin}/meet/StandinMeetingToken_01"
        val link = Intent(Intent.ACTION_VIEW, Uri.parse(address)).setClass(ctx, MeetingActivity::class.java)
        try {
            ActivityScenario.launch<MeetingActivity>(link).use { scenario ->
                compose.waitUntil(10_000) { scenario.state == Lifecycle.State.DESTROYED }
                assertEquals(listOf(address), opened.toList())
            }
        } finally {
            MeetingBrowser.seam = null
            Shots.post("/standin/talk/meeting", """{"reset":true}""")
        }
    }
}
