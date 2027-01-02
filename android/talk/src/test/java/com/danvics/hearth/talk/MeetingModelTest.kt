package com.danvics.hearth.talk

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.MeetingCallState
import com.danvics.hearth.core.MeetingInfo
import com.danvics.hearth.core.MeetingWaiter
import com.danvics.hearth.core.TalkMeetingInterface
import com.danvics.hearth.talk.meet.ChatLine
import com.danvics.hearth.talk.meet.MeetingDevices
import com.danvics.hearth.talk.meet.MeetingMedia
import com.danvics.hearth.talk.meet.MeetingModel
import com.danvics.hearth.talk.meet.MeetingStage
import com.danvics.hearth.talk.meet.MeetingUse
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableSharedFlow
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

    private fun info(me: String = "", lobby: String = "ask", admits: Boolean = false, waiting: List<MeetingWaiter> = emptyList(), organising: Boolean = false, webPage: String? = null) =
        MeetingInfo(
            title = "Weekly planning", organiser = "Demo Person", startsAtMs = 0, endsAtMs = null, ended = false, organising = organising,
            me = me, calls = true, callId = null, inCall = 0u, door = false, lobby = lobby, admits = admits, waiting = waiting, webPage = webPage,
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
        /** What fails, when the test says so. */
        var infoFails: CoreException? = null
        var endFails: CoreException? = null
        var decideFails: CoreException? = null
        override suspend fun info() = infoFails?.let { throw it } ?: info
        override suspend fun joinAsGuest(name: String) = info.copy(me = name).also { info = it }
        override suspend fun call(video: Boolean): MeetingCallState { knocks++; return answers.removeFirst() }
        override suspend fun leave(callId: Long) { left = callId }
        override suspend fun decide(who: List<Long>, admit: Boolean): MeetingInfo { decideFails?.let { throw it }; decided = who to admit; return info.copy(waiting = emptyList()) }
        override suspend fun setDoor(open: Boolean) = decideFails?.let { throw it } ?: info.copy(door = open)
        override suspend fun end() { endFails?.let { throw it }; ended = true }
        override suspend fun endCall(callId: Long): Boolean { endFails?.let { throw it }; if (mayEndCall) callsEnded += callId; return mayEndCall }
    }

    private class Media : MeetingMedia {
        var connected: String? = null
        var leaves = 0
        var connectFails: Exception? = null
        /** Holds the joining until the test lets it go on. */
        var connecting: CompletableDeferred<Unit>? = null
        /** What the others hear and see, turned on as the call is joined. */
        var heard = false
        var seen = false
        override suspend fun connect(url: String, token: String, video: Boolean): MeetingDevices {
            connectFails?.let { throw it }
            connected = token
            connecting?.await()
            heard = true
            if (video) seen = true
            return MeetingDevices(true, video)
        }
        /** False: the microphone and the camera stay on whatever they are asked. */
        var turnsOff = true
        override suspend fun setMicrophone(on: Boolean) = (on || !turnsOff).also { heard = it }
        override suspend fun setCamera(on: Boolean) = (on || !turnsOff).also { seen = it }
        override suspend fun leave() { leaves++ }
        override val lost = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
        override val chat: StateFlow<List<ChatLine>> = MutableStateFlow(emptyList())
        override val unread: StateFlow<Int> = MutableStateFlow(0)
        override suspend fun say(text: String) = true
        override fun chatSeen(open: Boolean) = Unit
        override val people: StateFlow<List<String>> = MutableStateFlow(emptyList())
        @Composable override fun Remote(modifier: Modifier) = Unit
        @Composable override fun Self(modifier: Modifier) = Unit
    }

    /** Held on another service: the browser's, with no name asked here. */
    @Test fun another_services_meeting_is_the_browsers() {
        val meeting = Meeting(info(webPage = "https://hearth.example/meet/x"), ArrayDeque())
        assertEquals(MeetingStage.Elsewhere("https://hearth.example/meet/x"), MeetingModel(meeting, Media()).ui.value.stage)
        assertEquals(0, meeting.knocks)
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

    /** Kept going behind other apps from the lobby to the end, as what is
     *  on: a camera turned off is no longer named. */
    @Test fun it_is_held_from_the_lobby_to_the_end() {
        val meeting = Meeting(info(me = "Bo"), ArrayDeque(listOf(MeetingCallState.Waiting, MeetingCallState.Joined(900, "wss://lk", "t-1"))))
        val held = ArrayList<MeetingUse?>()
        val m = MeetingModel(meeting, Media(), everyMs = 1000, hold = { held += it })
        assertTrue("nothing is held before Join", held.isEmpty())
        m.join(video = true)
        assertEquals(MeetingStage.Waiting, m.ui.value.stage)
        assertEquals(listOf<MeetingUse?>(MeetingUse("Weekly planning", microphone = true, camera = true)), held)
        main.dispatcher.scheduler.advanceTimeBy(1001)
        m.toggleCamera()
        assertEquals(MeetingUse("Weekly planning", microphone = true, camera = false), held.last())
        m.leave()
        assertEquals(null, held.last())
        assertEquals(3, held.size)
    }

    /** The room closed from the other side: said to be over when the
     *  meeting ended, offered again when only its call did. */
    @Test fun a_call_closed_from_the_other_side_does_not_stay_on() {
        for (over in listOf(true, false)) {
            val meeting = Meeting(info(me = "Bo", lobby = ""), ArrayDeque(listOf(MeetingCallState.Joined(900, "wss://lk", "t-1"))))
            val media = Media()
            val held = ArrayList<MeetingUse?>()
            val m = MeetingModel(meeting, media, hold = { held += it })
            m.join(video = false)
            assertEquals(MeetingStage.InCall(900), m.ui.value.stage)
            meeting.info = meeting.info.copy(ended = over)
            media.lost.tryEmit(Unit)
            assertEquals(if (over) MeetingStage.Gone(ended = true) else MeetingStage.Ready, m.ui.value.stage)
            assertTrue(m.ui.value.callOver)
            assertEquals(null, held.last())
        }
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

    /** Admit, Deny and the door that Hearth did not do are said; who waits
     *  and the switch stay as they were, for another try. */
    @Test fun what_hearth_did_not_do_at_the_door_is_said() {
        val waiting = listOf(MeetingWaiter(-1, "Ada Visitor"))
        val meeting = Meeting(info(me = "Demo Person", lobby = "", admits = true, waiting = waiting, organising = true), ArrayDeque(listOf(MeetingCallState.Joined(900, "wss://lk", "t-demo"))))
        val m = MeetingModel(meeting, Media())
        m.join(video = false)
        meeting.decideFails = CoreException.Refused(503u, "unavailable", "Try again later.")
        for (press in listOf({ m.admit(listOf(-1L), true) }, { m.admit(listOf(-1L), false) })) {
            press()
            assertEquals("Try again later.", m.ui.value.error)
            assertEquals(listOf("Ada Visitor"), m.ui.value.info?.waiting?.map { it.name })
        }
        meeting.decideFails = CoreException.Offline()
        m.setDoor(true)
        assertEquals("", m.ui.value.error)
        assertEquals(false, m.ui.value.info?.door)
        meeting.decideFails = null
        m.setDoor(true)
        assertEquals(null, m.ui.value.error)
        assertEquals(true, m.ui.value.info?.door)
    }

    /** A microphone that could not be turned off is shown on, and said. */
    @Test fun a_mute_that_failed_is_not_shown_as_muted() {
        val media = Media().apply { turnsOff = false }
        val m = MeetingModel(Meeting(info(me = "Bo", lobby = ""), ArrayDeque(listOf(MeetingCallState.Joined(900, "wss://lk", "t-1")))), media)
        m.join(video = false)
        m.toggleMic()
        assertTrue(m.ui.value.mic)
        assertEquals("Could not mute", m.ui.value.error)
        media.turnsOff = true
        m.toggleMic()
        assertFalse(m.ui.value.mic)
        assertEquals(null, m.ui.value.error)
    }

    /** Muted and the camera off while still coming in: neither is heard or
     *  seen after, as the screen shows. */
    @Test fun what_is_turned_off_while_coming_in_stays_off() {
        val media = Media().apply { connecting = CompletableDeferred() }
        val m = MeetingModel(Meeting(info(me = "Bo", lobby = ""), ArrayDeque(listOf(MeetingCallState.Joined(900, "wss://lk", "t-1")))), media)
        m.join(video = true)
        m.toggleMic()
        m.toggleCamera()
        media.connecting!!.complete(Unit)
        assertFalse(m.ui.value.mic)
        assertFalse(media.heard)
        assertFalse(m.ui.value.camera)
        assertFalse(media.seen)
    }

    /** Joined with audio only, the camera turned on while still coming in
     *  is shown on. */
    @Test fun a_camera_turned_on_while_coming_in_is_shown() {
        val media = Media().apply { connecting = CompletableDeferred() }
        val m = MeetingModel(Meeting(info(me = "Bo", lobby = ""), ArrayDeque(listOf(MeetingCallState.Joined(900, "wss://lk", "t-1")))), media)
        m.join(video = false)
        m.toggleCamera()
        media.connecting!!.complete(Unit)
        assertTrue(m.ui.value.camera)
        assertTrue(media.seen)
    }

    /** The same for the camera, also to what keeps the meeting going. */
    @Test fun a_camera_that_did_not_turn_off_is_not_shown_as_off() {
        val media = Media().apply { turnsOff = false }
        val held = ArrayList<MeetingUse?>()
        val m = MeetingModel(Meeting(info(me = "Bo", lobby = ""), ArrayDeque(listOf(MeetingCallState.Joined(900, "wss://lk", "t-1")))), media, hold = { held += it })
        m.join(video = true)
        m.toggleCamera()
        assertTrue(m.ui.value.camera)
        assertEquals("Could not turn the camera off", m.ui.value.error)
        assertEquals(true, held.last()?.camera)
        media.turnsOff = true
        m.toggleCamera()
        assertFalse(m.ui.value.camera)
        assertEquals(null, m.ui.value.error)
    }

    /** Hearth out of reach, or a fault of its own, is no ended meeting. */
    @Test fun a_meeting_that_cannot_be_read_has_not_ended() {
        for ((fault, said) in listOf(CoreException.Offline() to "", CoreException.Refused(503u, "unavailable", "Try again later.") to "Try again later.")) {
            val m = MeetingModel(Meeting(info(), ArrayDeque()).apply { infoFails = fault }, Media())
            assertEquals(MeetingStage.Gone(ended = false), m.ui.value.stage)
            assertEquals(said, m.ui.value.error)
        }
    }

    /** End for everyone that did not reach Hearth: still in the call, and
     *  told, for the organiser and for the event's other people. */
    @Test fun an_end_that_failed_is_not_shown_as_ended() {
        for (organising in listOf(true, false)) {
            val meeting = Meeting(info(me = "Demo Person", lobby = "", admits = true, organising = organising), ArrayDeque(listOf(MeetingCallState.Joined(900, "wss://lk", "t-1"))))
            meeting.endFails = CoreException.Offline()
            val media = Media()
            val m = MeetingModel(meeting, media)
            m.join(video = false)
            m.leave(endForEveryone = true)
            assertEquals(MeetingStage.InCall(900), m.ui.value.stage)
            assertEquals("", m.ui.value.error)
            assertEquals(0, media.leaves)
            assertFalse("may be tried again", m.ui.value.endRefused)
            meeting.endFails = null
            m.leave(endForEveryone = true)
            assertEquals(MeetingStage.Left, m.ui.value.stage)
        }
    }
}
