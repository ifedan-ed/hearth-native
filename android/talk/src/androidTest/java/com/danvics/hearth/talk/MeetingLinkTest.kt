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
import com.danvics.hearth.talk.meet.MeetingActivity
import com.danvics.hearth.talk.meet.MeetingBrowser
import org.junit.Assert.assertTrue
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

    /** A booking's meeting held on plugNmeet (Maintainer, 2026-12-23: both
     *  Joins answered "Calls are not on for this server"): one Join with
     *  the service's name, the same lobby, then its address opened. */
    @Test
    fun aMeetingOnAnOutsideServiceOpensThere() {
        Shots.signedOut()
        Shots.post("/standin/talk/meeting", """{"reset":true,"provider":"plugnmeet"}""")
        val opened = java.util.concurrent.CopyOnWriteArrayList<String>()
        MeetingBrowser.seam = { opened += it }
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val link = Intent(Intent.ACTION_VIEW, Uri.parse("${Shots.origin}/meet/StandinMeetingToken_01"))
            .setClass(ctx, MeetingActivity::class.java)
        try {
            ActivityScenario.launch<MeetingActivity>(link).use { Shots.guard("aMeetingOnAnOutsideServiceOpensThere") {
                compose.until("meeting-name")
                compose.onNodeWithTag("meeting-name").performTextInput("Ada Visitor")
                compose.untilStill("meeting-continue", quietMs = 400)
                compose.onNodeWithTag("meeting-continue").performClick()
                compose.until("meeting-join-service")
                compose.onNodeWithTag("meeting-join-audio").assertDoesNotExist()
                Shots.shot("meeting-service")
                compose.onNodeWithTag("meeting-join-service").performClick()
                compose.until("meeting-waiting")
                Shots.post("/standin/talk/meeting", """{"admit":true}""")
                compose.waitUntil(10_000) { opened.isNotEmpty() }
                compose.until("meeting-join-service")
                assertTrue("$opened", opened.single().startsWith("https://meet.standin.example/"))
            } }
        } finally {
            MeetingBrowser.seam = null
            Shots.post("/standin/talk/meeting", """{"reset":true}""")
        }
    }
}
