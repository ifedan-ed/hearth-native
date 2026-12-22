package com.danvics.hearth.talk

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import com.danvics.hearth.core.MeetingCallState
import com.danvics.hearth.core.MeetingInfo
import com.danvics.hearth.core.MeetingService
import com.danvics.hearth.core.MeetingServiceJoin
import com.danvics.hearth.core.MeetingServiceState
import com.danvics.hearth.core.MeetingWaiter
import com.danvics.hearth.core.TalkMeetingInterface
import com.danvics.hearth.talk.meet.ChatLine
import com.danvics.hearth.talk.meet.MeetingDevices
import com.danvics.hearth.talk.meet.MeetingMedia
import com.danvics.hearth.talk.meet.MeetingModel
import com.danvics.hearth.talk.meet.MeetingStage
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/**
 * A meeting joined from its link: a guest's name, the lobby's knock asked
 * again until someone lets them in, the call connected; the organiser's
 * Admit; turned away; End for everyone. Over a stand-in meeting and call.
 */
class MeetingModelTest {
    @get:Rule val main = MainRule()

    private fun info(me: String = "", lobby: String = "ask", admits: Boolean = false, waiting: List<MeetingWaiter> = emptyList(), organising: Boolean = false, service: MeetingService? = null) =
        MeetingInfo(
            title = "Weekly planning", organiser = "Demo Person", startsAtMs = 0, endsAtMs = null, ended = false, organising = organising,
            me = me, calls = true, callId = null, inCall = 0u, door = false, lobby = lobby, admits = admits, waiting = waiting, service = service,
        )

    /** A meeting whose call answers what the test says, counting knocks. */
    private class Meeting(var info: MeetingInfo, val answers: ArrayDeque<MeetingCallState>) : TalkMeetingInterface {
        var knocks = 0
        var decided: Pair<List<Long>, Boolean>? = null
        var left = 0L
        var ended = false
        /** Hearth's answer to End for everyone in the call; the calls ended. */
        var mayEndCall = true
        val callsEnded = ArrayList<Long>()
        override fun guestToken(): String? = null
        override suspend fun info() = info
        override suspend fun joinAsGuest(name: String) = info.copy(me = name).also { info = it }
        override suspend fun call(video: Boolean): MeetingCallState { knocks++; return answers.removeFirst() }
        /** An outside service's answers, and the ids asked for. */
        val opens = ArrayDeque<MeetingServiceJoin>()
        val asked = ArrayList<String>()
        override suspend fun openService(service: String): MeetingServiceJoin { asked += service; return opens.removeFirst() }
        override fun page() = "https://hearth.example/meet/x"
        override suspend fun leave(callId: Long) { left = callId }
        override suspend fun decide(who: List<Long>, admit: Boolean): MeetingInfo { decided = who to admit; return info.copy(waiting = emptyList()) }
        override suspend fun setDoor(open: Boolean) = info.copy(door = open)
        override suspend fun end() { ended = true }
        override suspend fun endCall(callId: Long): Boolean { if (mayEndCall) callsEnded += callId; return mayEndCall }
    }

    private class Media : MeetingMedia {
        var connected: String? = null
        var leaves = 0
        override suspend fun connect(url: String, token: String, video: Boolean): MeetingDevices { connected = token; return MeetingDevices(true, video) }
        override suspend fun setMicrophone(on: Boolean) = on
        override suspend fun setCamera(on: Boolean) = on
        override suspend fun leave() { leaves++ }
        override val chat: StateFlow<List<ChatLine>> = MutableStateFlow(emptyList())
        override val unread: StateFlow<Int> = MutableStateFlow(0)
        override suspend fun say(text: String) = true
        override fun chatSeen(open: Boolean) = Unit
        override val people: StateFlow<List<String>> = MutableStateFlow(emptyList())
        @Composable override fun Remote(modifier: Modifier) = Unit
        @Composable override fun Self(modifier: Modifier) = Unit
    }

    /** A meeting on plugNmeet: never Talk's call; the lobby, then the
     *  service's address, once and only while the page is in front. */
    @Test fun an_outside_service_opens_after_the_lobby() {
        val meeting = Meeting(info(me = "Ada", service = MeetingService("plugnmeet", "plugNmeet", MeetingServiceState.READY)), ArrayDeque())
        meeting.opens += listOf(MeetingServiceJoin.Waiting, MeetingServiceJoin.Open("https://meet.example/?t=1"), MeetingServiceJoin.Open("https://meet.example/?t=2"))
        val media = Media()
        val m = MeetingModel(meeting, media, everyMs = 1000)
        m.join(video = true)
        assertEquals(MeetingStage.Waiting, m.ui.value.stage)
        m.visible = false
        main.dispatcher.scheduler.advanceTimeBy(1001)
        assertEquals("behind another app nothing opens", null, m.ui.value.open)
        m.visible = true
        main.dispatcher.scheduler.advanceTimeBy(1001)
        assertEquals("https://meet.example/?t=2", m.ui.value.open)
        assertEquals(MeetingStage.Ready, m.ui.value.stage)
        m.opened()
        assertEquals(null, m.ui.value.open)
        assertEquals(listOf("plugnmeet", "plugnmeet", "plugnmeet"), meeting.asked)
        assertEquals(0, meeting.knocks)
        assertEquals(null, media.connected)
    }

    @Test fun a_guest_names_themselves_waits_and_is_let_in() {
        val meeting = Meeting(info(), ArrayDeque(listOf(MeetingCallState.Waiting, MeetingCallState.Waiting, MeetingCallState.Joined(900, "wss://lk", "t-1"))))
        val media = Media()
        val m = MeetingModel(meeting, media, everyMs = 1000)
        assertEquals(MeetingStage.Name, m.ui.value.stage)
        m.setName("Ada Visitor")
        m.continueAsGuest()
        assertEquals(MeetingStage.Ready, m.ui.value.stage)
        m.join(video = false)
        assertEquals(MeetingStage.Waiting, m.ui.value.stage)
        main.dispatcher.scheduler.advanceTimeBy(1001)
        assertEquals(MeetingStage.Waiting, m.ui.value.stage)
        main.dispatcher.scheduler.advanceTimeBy(1001)
        assertEquals(MeetingStage.InCall(900), m.ui.value.stage)
        assertEquals(3, meeting.knocks)
        assertEquals("t-1", media.connected)
        m.leave()
        assertEquals(900L, meeting.left)
        assertEquals(MeetingStage.Left, m.ui.value.stage)
    }

    @Test fun turned_away_is_said() {
        val meeting = Meeting(info(me = "Bo"), ArrayDeque(listOf(MeetingCallState.TurnedAway)))
        val m = MeetingModel(meeting, Media())
        m.join(video = true)
        assertEquals(MeetingStage.TurnedAway, m.ui.value.stage)
    }

    @Test fun the_organiser_lets_people_in_and_ends_it_for_everyone() {
        val waiting = listOf(MeetingWaiter(-1, "Ada Visitor"))
        val meeting = Meeting(info(me = "Demo Person", lobby = "", admits = true, waiting = waiting, organising = true), ArrayDeque(listOf(MeetingCallState.Joined(900, "wss://lk", "t-demo"))))
        val media = Media()
        val m = MeetingModel(meeting, media, everyMs = 1000)
        m.join(video = true)
        assertEquals(MeetingStage.InCall(900), m.ui.value.stage)
        assertEquals(listOf("Ada Visitor"), m.ui.value.info?.waiting?.map { it.name })
        m.admit(listOf(-1L), true)
        assertEquals(listOf(-1L) to true, meeting.decided)
        assertTrue(m.ui.value.info?.waiting.orEmpty().isEmpty())
        m.leave(endForEveryone = true)
        assertTrue(meeting.ended)
        assertEquals(1, media.leaves)
    }

    /** One of the event's Hearth people (not the organiser) ends the call
     *  for everyone: the call's own end, not the meeting's; refused, they
     *  stay in the call and the choice goes. */
    @Test fun an_invitee_ends_the_call_for_everyone_or_is_refused() {
        val joined = { ArrayDeque(listOf<MeetingCallState>(MeetingCallState.Joined(901, "wss://lk", "t-ben"))) }
        val meeting = Meeting(info(me = "Ben", lobby = "", admits = true), joined())
        val media = Media()
        val m = MeetingModel(meeting, media, everyMs = 1000)
        m.join(video = false)
        m.leave(endForEveryone = true)
        assertEquals(listOf(901L), meeting.callsEnded)
        assertFalse("the meeting itself is the organiser's", meeting.ended)
        assertEquals(MeetingStage.Left, m.ui.value.stage)

        val refused = Meeting(info(me = "Ben", lobby = "", admits = true), joined()).apply { mayEndCall = false }
        val stays = MeetingModel(refused, Media(), everyMs = 1000)
        stays.join(video = false)
        stays.leave(endForEveryone = true)
        assertEquals(MeetingStage.InCall(901), stays.ui.value.stage)
        assertTrue(stays.ui.value.endRefused)
    }
}
