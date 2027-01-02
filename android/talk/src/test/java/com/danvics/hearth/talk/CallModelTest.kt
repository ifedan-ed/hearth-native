package com.danvics.hearth.talk

import com.danvics.hearth.core.CoreException
import com.danvics.hearth.talk.call.CallAudio
import com.danvics.hearth.talk.call.CallAudioSwitch
import com.danvics.hearth.core.BoardPoint
import com.danvics.hearth.talk.call.BoardModel
import com.danvics.hearth.talk.call.BoardSaved
import com.danvics.hearth.talk.call.BoardTool
import com.danvics.hearth.talk.call.CallEngine
import com.danvics.hearth.talk.call.CallModel
import com.danvics.hearth.talk.call.CallPerson
import com.danvics.hearth.talk.call.CallPacket
import com.danvics.hearth.talk.call.CallPhase
import com.danvics.hearth.talk.call.CallRoute
import com.danvics.hearth.talk.call.CallTopic
import com.danvics.hearth.talk.call.ScreenConsent
import com.danvics.hearth.talk.call.ScreenSize
import com.danvics.hearth.talk.model.CallJoin
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** A call's model over an engine that records what it is asked. */
class CallModelTest {
    @get:Rule val main = MainRule()

    private class Recorder(
        private val fail: Boolean = false,
        private val connecting: CompletableDeferred<Unit>? = null,
        /** What the microphone and the camera answer when asked for. */
        var works: Boolean = true,
        /** False: the microphone and the camera stay on whatever they are asked. */
        var turnsOff: Boolean = true,
    ) : CallEngine, CallAudioSwitch {
        val asked = ArrayList<String>()
        var joined: CallJoin? = null
        var microphoneAtJoin: Boolean? = null
        override val remoteVideo: StateFlow<Boolean> = MutableStateFlow(false)
        override val people = MutableStateFlow<List<CallPerson>>(emptyList())
        override val reconnecting = MutableStateFlow(false)
        /** What the next sample of received bytes says. */
        var bytes: Long? = 0
        override suspend fun receivedBytes(): Long? = bytes
        override var onLost: () -> Unit = {}
        override var onCameraFailed: () -> Unit = {}
        override suspend fun connect(join: CallJoin, microphone: Boolean, video: Boolean) {
            if (fail) error("no route")
            joined = join
            microphoneAtJoin = microphone
            asked += "connect video=$video"
            connecting?.await()
        }
        override suspend fun setMicrophone(on: Boolean): Boolean { asked += "mic $on"; return if (turnsOff) on && works else true }
        override suspend fun setCamera(on: Boolean): Boolean { asked += "camera $on"; return if (turnsOff) on && works else true }
        override fun flipCamera() { asked += "flip" }
        /** LiveKit's word on the shared screen; [works] says if it starts. */
        override val sharing = MutableStateFlow(false)
        /** The screens the others share. */
        override val shares = MutableStateFlow<Set<String>>(emptySet())
        override suspend fun shareScreen(consent: ScreenConsent): Boolean {
            asked += "share"
            sharing.value = works
            return works
        }
        override fun stopSharing() {
            if (sharing.value) asked += "stop sharing"
            sharing.value = false
        }
        override fun setHeld(held: Boolean) { asked += "held $held" }
        override val now = MutableStateFlow<CallAudio?>(null)
        override fun select(route: CallRoute) {
            asked += "sound $route"
            now.value = CallAudio(route, CallRoute.entries)
        }
        override fun preferSpeaker() { asked += "prefer speaker" }
        override fun rekey(key: ByteArray, index: Int) { asked += "rekey $index" }
        override suspend fun leave() { asked += "leave" }
        val packets = MutableSharedFlow<CallPacket>(extraBufferCapacity = 8)
        override val received = packets
        override suspend fun move(url: String, token: String) { asked += "move $url" }
        override suspend fun send(data: ByteArray, topic: String, to: String?) {
            asked += "send $topic ${String(data)}" + (to?.let { " to $it" } ?: "")
        }
        var isFirst = true
        override fun first(asker: String) = isFirst
    }

    /** A call whose sound the recorder switches too. */
    private fun CallModel(
        talk: TalkService, engine: Recorder, roomId: Long, name: String, video: Boolean, callId: Long?,
        clock: () -> Long = System::currentTimeMillis, endsUnanswered: Boolean = false, ringForMs: Long = 45_000, direct: Boolean = false,
        microphone: Boolean = true, camera: Boolean = video, onOver: (Boolean) -> Unit = {}, onTold: () -> Unit = {},
    ) = com.danvics.hearth.talk.call.CallModel(
        talk, engine, roomId, name, video, callId, clock, endsUnanswered, ringForMs, direct, engine, microphone, camera, onOver, onTold,
    )

    /**
     * Breakout rooms: Hearth's word moves the call into the room the plan
     * gives, a new board asked of it; the room's board packets draw; a
     * broadcast counts only from a hidden relay; the plan closed brings
     * the call back to the main room.
     */
    @Test fun a_call_follows_its_breakout_room_and_shows_the_board() {
        val engine = Recorder()
        val talk = Samples.talk()
        val m = CallModel(talk, engine, 1, "Family", video = false, callId = null)
        assertEquals(0, m.ui.value.breakoutRoom)
        talk.breakoutRoom = 2
        engine.packets.tryEmit(CallPacket(CallTopic.BREAKOUTS, """{"v":1}""".toByteArray()))
        assertEquals(2, m.ui.value.breakoutRoom)
        assertTrue(m.ui.value.breakoutEndsMs != null)
        assertEquals(listOf("move sample:-r2", """send hearth.board {"t":"q"}"""), engine.asked.takeLast(2))
        val rect = """{"t":"e","els":[{"id":"a","type":"rectangle","version":1,"versionNonce":3,"x":0,"y":0,"width":40,"height":20,"strokeColor":"#1e1e1e","index":"a0"}]}"""
        engine.packets.tryEmit(CallPacket(CallTopic.BOARD, rect.toByteArray(), "web-4"))
        assertEquals(listOf("rectangle"), m.board.ui.value.scene?.shapes?.map { it.kind })
        // Someone in the call, also a guest or one the call does not list
        // yet, is not the host.
        for (from in listOf("web-4", "-4")) {
            engine.packets.tryEmit(CallPacket(CallTopic.SAY, """{"text":"Two minutes"}""".toByteArray(), from))
            assertEquals("from '$from'", null, m.ui.value.said)
        }
        engine.packets.tryEmit(CallPacket(CallTopic.SAY, """{"text":"Two minutes"}""".toByteArray()))
        assertEquals("Two minutes", m.ui.value.said)
        talk.breakoutRoom = 0
        engine.packets.tryEmit(CallPacket(CallTopic.BREAKOUTS, """{"v":2}""".toByteArray()))
        assertEquals(0, m.ui.value.breakoutRoom)
        assertEquals(null, m.board.ui.value.scene)
        m.hangUp()
    }

    /**
     * The whiteboard drawn on here: it opens for everyone, and by itself
     * when someone else opens it; a line goes to
     * the room and its erasing after it; who came in first hands the board
     * to one who asks; a failed Save says so, and a second goes over the
     * first.
     */
    @Test fun the_board_is_drawn_on_and_kept() {
        val engine = Recorder()
        val kept = mutableListOf<String?>()
        val talk = object : TalkService by Samples.talk() {
            override suspend fun saveBoard(roomId: Long, board: com.danvics.hearth.core.CallBoard, picture: String, saved: String?): String {
                check(picture == "board.png") { "no picture" }
                kept += saved
                return "/Talk/Board"
            }
        }
        val m = CallModel(talk, engine, 1, "Family", video = false, callId = null)
        val b = m.board
        fun sent() = engine.asked.filter { it.startsWith("send hearth.board") }.drop(1)
        fun wait() {
            main.dispatcher.scheduler.advanceTimeBy(BoardModel.SEND_EVERY_MS + 1)
            main.dispatcher.scheduler.runCurrent()
        }
        b.open()
        assertEquals(listOf("""send hearth.board {"t":"o"}"""), sent())
        assertTrue(b.ui.value.open)
        b.down(BoardPoint(0.0, 0.0))
        b.move(listOf(BoardPoint(20.0, 0.0), BoardPoint(60.0, 0.0)), 5.0)
        assertEquals(3, b.ui.value.drawing?.points?.size)
        b.up()
        assertEquals(null, b.ui.value.drawing)
        assertEquals(listOf("freedraw"), b.ui.value.scene?.shapes?.map { it.kind })
        wait()
        assertTrue(sent().last().let { "\"freedraw\"" in it && "\"isDeleted\":false" in it })

        engine.packets.tryEmit(CallPacket(CallTopic.BOARD, """{"t":"q"}""".toByteArray(), "web-4"))
        val (elements, shown) = sent().takeLast(2)
        assertTrue(elements.contains("""{"t":"s"""") && elements.endsWith(" to web-4"))
        assertEquals("that it is open too", """send hearth.board {"t":"o"} to web-4""", shown)
        engine.isFirst = false
        val before = sent().size
        engine.packets.tryEmit(CallPacket(CallTopic.BOARD, """{"t":"q"}""".toByteArray(), "web-4"))
        assertEquals(before, sent().size)

        b.choose(BoardTool.Eraser)
        b.down(BoardPoint(30.0, -20.0))
        b.move(listOf(BoardPoint(30.0, 20.0)), 5.0)
        b.up()
        assertEquals(0, b.ui.value.scene?.shapes?.size)
        wait()
        assertTrue("\"isDeleted\":true" in sent().last())

        b.choose(BoardTool.Text)
        b.down(BoardPoint(5.0, 5.0))
        b.up()
        assertEquals(BoardPoint(5.0, 5.0), b.ui.value.writing)
        b.write("Ideas")
        assertEquals(listOf("Ideas"), b.ui.value.scene?.shapes?.map { it.text })

        b.save { "none" }
        assertEquals(BoardSaved.Failed, b.ui.value.saved)
        b.save { "board.png" }
        b.save { "board.png" }
        assertEquals(listOf(null, "/Talk/Board"), kept)
        assertEquals(BoardSaved.Again, b.ui.value.saved)

        m.hangUp()
    }

    /**
     * Who opened the board last closes it for everyone; anyone else only
     * leaves it. Closed, a stroke still under way is taken in and brings
     * nothing back, only opening it does. The call's end tells nobody.
     */
    @Test fun the_board_closes_for_everyone_with_who_opened_it() {
        val engine = Recorder()
        val m = CallModel(Samples.talk(), engine, 1, "Family", video = false, callId = null)
        val b = m.board
        fun comes(packet: String) = engine.packets.tryEmit(CallPacket(CallTopic.BOARD, packet.toByteArray(), "web-4"))
        fun sent() = engine.asked.filter { it.startsWith("send hearth.board") }.drop(1).map { it.removePrefix("send hearth.board ") }
        fun box(id: String) = """{"t":"e","els":[{"id":"$id","type":"rectangle","version":1,"versionNonce":3,"x":0,"y":0,"width":40,"height":20,"strokeColor":"#1e1e1e","index":"a0"}]}"""
        val o = """{"t":"o"}"""
        val c = """{"t":"c"}"""

        b.open()
        b.close()
        assertEquals(listOf(o, c), sent())
        comes(box("a"))
        assertFalse("a stroke under way does not reopen it", b.ui.value.open)
        b.open()
        assertEquals(listOf(o, c, o), sent())
        assertEquals("the drawing stayed", 1, b.ui.value.scene?.shapes?.size)

        // Closed and opened by somebody else: it is theirs to close.
        comes(c)
        comes(o)
        b.close()
        assertEquals(listOf(o, c, o), sent())
        comes(box("b"))
        assertFalse("it stays away once left", b.ui.value.open)
        comes(c)
        comes(o)
        assertTrue("opened again for everyone", b.ui.value.open)
        b.choose(BoardTool.Text)
        b.down(BoardPoint(5.0, 5.0))
        comes(c)
        assertFalse(b.ui.value.open)
        assertEquals(null, b.ui.value.writing)
        assertEquals(2, b.ui.value.scene?.shapes?.size)

        b.open()
        m.hangUp()
        assertEquals("the call's end closes it for nobody else", listOf(o, c, o, o), sent())
    }

    /**
     * A screen someone else starts to share takes the board's place, on
     * this phone alone; one already shared does not keep the board away,
     * nor does the same one told again or after a reconnect.
     */
    @Test fun a_shared_screen_takes_the_boards_place_once() {
        val engine = Recorder()
        val m = CallModel(Samples.talk(), engine, 1, "Family", video = false, callId = null)
        val b = m.board
        fun sent() = engine.asked.count { it.startsWith("send hearth.board") }
        b.open()
        val before = sent()
        engine.shares.value = setOf("TR_1")
        assertFalse(b.ui.value.open)
        assertEquals("nobody is told", before, sent())
        b.open()
        assertTrue("its button brings it back", b.ui.value.open)
        engine.shares.value = emptySet()
        engine.shares.value = setOf("TR_1")
        assertTrue("the same share after a reconnect", b.ui.value.open)
        engine.shares.value = setOf("TR_1", "TR_2")
        assertFalse("another person's share", b.ui.value.open)
        engine.packets.tryEmit(CallPacket(CallTopic.BOARD, """{"t":"c"}""".toByteArray(), "web-4"))
        engine.packets.tryEmit(CallPacket(CallTopic.BOARD, """{"t":"o"}""".toByteArray(), "web-4"))
        assertTrue("the newest: the board opened after the share", b.ui.value.open)
        m.hangUp()
    }

    @Test fun a_call_connects_switches_and_hangs_up() {
        val engine = Recorder()
        var clock = 1_000L
        val m = CallModel(Samples.talk(), engine, 2, "Ada Okafor", video = true, callId = null, clock = { clock })
        assertEquals("nobody in yet: Calling, and it rings", CallPhase.Calling, m.ui.value.phase)
        assertTrue(m.ui.value.ringing)
        engine.people.value = listOf(CallPerson("ada", "Ada Okafor", video = true))
        assertEquals(CallPhase.Live(1_000), m.ui.value.phase)
        assertFalse("answered: the ring stops", m.ui.value.ringing)
        engine.people.value = emptyList()
        assertFalse("they left: it does not ring again", m.ui.value.ringing)
        assertEquals(32, engine.joined?.key?.size)
        m.toggleMicrophone()
        assertFalse(m.ui.value.microphone)
        m.toggleSpeaker()
        m.flipCamera()
        m.hangUp()
        assertEquals(CallPhase.Ended(null), m.ui.value.phase)
        assertEquals(
            listOf("prefer speaker", "connect video=true", """send hearth.board {"t":"q"}""", "mic false", "sound Earpiece", "flip", "leave"),
            engine.asked,
        )
    }

    /** The system's yes; the recorder never opens it. */
    private val consent = ScreenConsent { error("not opened here") }

    @Test fun a_screen_is_shared_stopped_and_shared_again() {
        val engine = Recorder()
        val m = CallModel(Samples.talk(), engine, 2, "Ada", video = false, callId = null)
        assertFalse(m.ui.value.sharing)
        m.shareScreen(consent)
        assertTrue(m.ui.value.sharing)
        assertTrue("the microphone stays as it was", m.ui.value.microphone)
        m.stopSharing()
        assertFalse(m.ui.value.sharing)
        m.shareScreen(consent)
        assertTrue(m.ui.value.sharing)
        // The system's own Stop, or the phone locked.
        engine.sharing.value = false
        assertFalse(m.ui.value.sharing)
        assertFalse("that is no failure", m.ui.value.shareFailed)
        assertEquals("and no end of the call", CallPhase.Calling, m.ui.value.phase)
        assertEquals(listOf("share", "stop sharing", "share"), engine.asked.takeLast(3))
        m.hangUp()
    }

    /** The system refuses after the person's yes: said, until the next try. */
    @Test fun a_screen_that_cannot_be_shared_is_said() {
        val engine = Recorder(works = false)
        val m = CallModel(Samples.talk(), engine, 2, "Ada", video = false, callId = null)
        m.shareScreen(consent)
        assertTrue(m.ui.value.shareFailed && !m.ui.value.sharing)
        engine.works = true
        m.shareScreen(consent)
        assertTrue(!m.ui.value.shareFailed && m.ui.value.sharing)
        m.hangUp()
    }

    /** However the call ends, and on hold, nothing of the screen is sent: on
     *  hanging up before Hearth is told. Off hold it does not come back. */
    @Test fun a_shared_screen_ends_with_the_call_and_on_hold() {
        val hangingUp = CompletableDeferred<Unit>()
        val engine = Recorder()
        val m = CallModel(Told(Samples.talk(), hangingUp = hangingUp), engine, 2, "Ada", video = false, callId = null)
        m.shareScreen(consent)
        m.hangUp()
        assertFalse(m.ui.value.sharing)
        assertEquals("before Hearth's answer", "stop sharing", engine.asked.last())
        hangingUp.complete(Unit)
        assertEquals(listOf("stop sharing", "leave"), engine.asked.takeLast(2))
        m.shareScreen(consent)
        assertEquals("no share after the call", "leave", engine.asked.last())

        val lost = Recorder()
        val other = CallModel(Samples.talk(), lost, 2, "Ada", video = false, callId = null)
        other.shareScreen(consent)
        other.hold(true)
        assertFalse(other.ui.value.sharing)
        other.shareScreen(consent)
        assertFalse("not on hold", other.ui.value.sharing)
        other.hold(false)
        assertFalse(other.ui.value.sharing)
        other.shareScreen(consent)
        assertTrue(other.ui.value.sharing)
        lost.onLost()
        assertEquals(listOf("stop sharing", "leave"), lost.asked.takeLast(2))
        assertFalse(other.ui.value.sharing)
    }

    @Test fun a_shared_screen_keeps_its_shape() {
        assertEquals(1920 to 864, ScreenSize.fit(1080, 2400))
        assertEquals(1920 to 1200, ScreenSize.fit(2560, 1600))
        assertEquals("never enlarged", 1280 to 720, ScreenSize.fit(720, 1280))
    }

    /** What the model tells Hearth as a call ends, over the samples. */
    private class Told(
        private val talk: TalkService,
        private val ticket: CompletableDeferred<Unit>? = null,
        private val hangingUp: CompletableDeferred<Unit>? = null,
    ) : TalkService by talk {
        val said = ArrayList<String>()
        override val events = MutableSharedFlow<TalkEvent>(extraBufferCapacity = 8)
        override suspend fun startCall(roomId: Long, video: Boolean): CallJoin {
            val result = talk.startCall(roomId, video)
            ticket?.await()
            return result
        }
        override suspend fun joinCall(roomId: Long, callId: Long): CallJoin {
            val result = talk.joinCall(roomId, callId)
            ticket?.await()
            return result
        }
        override fun leftCall(callId: Long) { said += "left"; talk.leftCall(callId) }
        override suspend fun hangUpCall(callId: Long) {
            hangingUp?.await()
            said += "hung up"
            talk.hangUpCall(callId)
        }
    }

    /** A slow ticket must never open the microphone after Hang up.
     *  Either side can end an incoming call while its answer is pending. */
    @Test fun a_late_ticket_cannot_reopen_an_ended_call() {
        for (incoming in listOf(null, 77L)) {
            val ticket = CompletableDeferred<Unit>()
            val told = Told(Samples.talk(), ticket)
            val engine = Recorder()
            val call = CallModel(told, engine, 2, "Ada", video = true, callId = incoming)
            assertEquals(CallPhase.Connecting, call.ui.value.phase)
            call.hangUp()
            call.hangUp()
            assertEquals(CallPhase.Ended(null), call.ui.value.phase)
            assertTrue(told.said.isEmpty())
            ticket.complete(Unit)
            assertEquals(listOf("hung up"), told.said)
            assertEquals(listOf("prefer speaker", "leave"), engine.asked)
            assertEquals(CallPhase.Ended(null), call.ui.value.phase)
        }
    }

    @Test fun a_remote_end_while_answering_only_forgets_the_late_ticket() {
        val ticket = CompletableDeferred<Unit>()
        val told = Told(Samples.talk(), ticket)
        val engine = Recorder()
        val call = CallModel(told, engine, 2, "Ada", video = false, callId = 77)
        told.events.tryEmit(TalkEvent.CallChanged(2, 78, active = false))
        assertEquals(CallPhase.Connecting, call.ui.value.phase)
        told.events.tryEmit(TalkEvent.CallChanged(2, 77, active = false))
        ticket.complete(Unit)
        assertEquals(listOf("left"), told.said)
        assertEquals(listOf("leave"), engine.asked)
        assertEquals(CallPhase.Ended(null), call.ui.value.phase)
        assertFalse(call.ui.value.endedHere)
    }

    @Test fun controls_pressed_while_waiting_for_a_ticket_decide_what_is_published() {
        val ticket = CompletableDeferred<Unit>()
        val told = Told(Samples.talk(), ticket)
        val engine = Recorder()
        val call = CallModel(told, engine, 2, "Ada", video = true, callId = null)
        call.toggleMicrophone()
        call.toggleCamera()
        call.toggleSpeaker()
        assertEquals("the devices wait for the ticket, the sound does not", listOf("prefer speaker", "sound Earpiece"), engine.asked)
        ticket.complete(Unit)
        assertEquals(false, engine.microphoneAtJoin)
        assertEquals("connect video=false", engine.asked[2])
        call.hangUp()
    }

    @Test fun an_ended_call_ignores_late_media_and_stops_listening() {
        val connecting = CompletableDeferred<Unit>()
        val engine = Recorder(connecting = connecting)
        val told = Told(Samples.talk())
        val call = CallModel(told, engine, 2, "Ada", video = false, callId = 77)
        assertEquals(1, told.events.subscriptionCount.value)
        call.hangUp()
        connecting.complete(Unit)
        engine.people.value = listOf(CallPerson("ada", "Ada", video = true))
        engine.reconnecting.value = true
        engine.onLost()
        call.toggleMicrophone()
        call.toggleCamera()
        assertEquals(0, told.events.subscriptionCount.value)
        assertEquals(listOf("hung up"), told.said)
        assertEquals(listOf("connect video=false", "leave"), engine.asked)
        assertEquals(CallPhase.Ended(null), call.ui.value.phase)
        assertFalse(call.ui.value.ringing || call.ui.value.reconnecting)
        assertTrue(call.ui.value.people.isEmpty())
    }

    /** The ring timer cancels itself when it ends a direct call. The
     *  suspended hang-up must finish before the engine is released. */
    @OptIn(kotlinx.coroutines.ExperimentalCoroutinesApi::class)
    @Test fun an_unanswered_call_finishes_its_suspended_hang_up() {
        val hangingUp = CompletableDeferred<Unit>()
        val told = Told(Samples.talk(), hangingUp = hangingUp)
        val engine = Recorder()
        val call = CallModel(told, engine, 2, "Ada", video = false, callId = null, endsUnanswered = true, ringForMs = 1000)
        main.dispatcher.scheduler.advanceTimeBy(1_001)
        assertEquals(CallPhase.Ended(CallModel.NO_ANSWER), call.ui.value.phase)
        assertFalse("leave" in engine.asked)
        hangingUp.complete(Unit)
        main.dispatcher.scheduler.runCurrent()
        assertEquals(listOf("hung up"), told.said)
        assertEquals("leave", engine.asked.last())
    }

    @Test fun hanging_up_tells_hearth_and_a_lost_call_only_ends_here() {
        // The person's own press is a hang-up Hearth hears of (a direct
        // chat's call is then over for both at once).
        val told = Told(Samples.talk())
        val m = CallModel(told, Recorder(), 2, "Ada Okafor", video = false, callId = null)
        m.hangUp()
        assertEquals(listOf("hung up"), told.said)

        // LiveKit giving the call up ends it on the screen (it once stayed
        // live, counting, without sound) and is no hang-up: the call may
        // go on for the others or on the person's other device.
        val lostTold = Told(Samples.talk())
        val engine = Recorder()
        val lost = CallModel(lostTold, engine, 2, "Ada Okafor", video = false, callId = null)
        assertTrue(lost.ui.value.phase is CallPhase.Calling)
        engine.onLost()
        assertEquals(CallPhase.Ended(null), lost.ui.value.phase)
        assertEquals(listOf("left"), lostTold.said)
        assertEquals("leave", engine.asked.last())
    }

    /** A host of a group's call ends it for everyone: offered from the
     *  plan, over at once here; never offered in a direct chat (hanging
     *  up ends that for both); a refusal takes it away and the call goes on. */
    @Test fun a_host_ends_a_group_call_for_everyone() {
        val told = Told(Samples.talk())
        val m = CallModel(told, Recorder(), 1, "Family", video = false, callId = null)
        assertTrue(m.ui.value.mayEndForEveryone)
        m.endForEveryone()
        assertEquals(CallPhase.Ended(null), m.ui.value.phase)
        assertTrue("closes at once", m.ui.value.endedHere)
        assertFalse("no hang-up besides", "hung up" in told.said)

        val direct = CallModel(Samples.talk(), Recorder(), 2, "Ada Okafor", video = false, callId = null, direct = true)
        assertFalse(direct.ui.value.mayEndForEveryone)
        direct.hangUp()

        val refusing = Samples.talk()
        val refused = CallModel(refusing, Recorder(), 1, "Family", video = false, callId = null)
        refusing.mayEndCalls = false
        refused.endForEveryone()
        assertFalse(refused.ui.value.mayEndForEveryone)
        assertEquals(CallPhase.Calling, refused.ui.value.phase)
        refused.hangUp()
    }

    /** Not ended for want of Hearth: the call goes on, said, and the button
     *  stays for another try. */
    @Test fun an_end_for_everyone_that_failed_is_said() {
        val talk = Samples.talk()
        val failing = object : TalkService by talk {
            var fault: CoreException? = CoreException.Offline()
            override suspend fun endCall(roomId: Long, callId: Long): Boolean = fault?.let { throw it } ?: talk.endCall(roomId, callId)
        }
        val m = CallModel(failing, Recorder(), 1, "Family", video = false, callId = null)
        m.endForEveryone()
        assertEquals("", m.ui.value.problem)
        assertEquals(CallPhase.Calling, m.ui.value.phase)
        assertTrue(m.ui.value.mayEndForEveryone)
        m.problemSaid()
        failing.fault = CoreException.Refused(503u, "unavailable", "Try again later.")
        m.endForEveryone()
        assertEquals("Try again later.", m.ui.value.problem)
        failing.fault = null
        m.endForEveryone()
        assertEquals(CallPhase.Ended(null), m.ui.value.phase)
    }

    /** A microphone that could not be turned off is shown on, and said. */
    @Test fun a_mute_that_failed_is_not_shown_as_muted() {
        val engine = Recorder(turnsOff = false)
        val m = CallModel(Samples.talk(), engine, 2, "Ada Okafor", video = false, callId = null)
        m.toggleMicrophone()
        assertTrue(m.ui.value.microphone)
        assertEquals("Could not mute", m.ui.value.problem)
        m.problemSaid()
        engine.turnsOff = true
        m.toggleMicrophone()
        assertFalse(m.ui.value.microphone)
        assertEquals(null, m.ui.value.problem)
        m.hangUp()
    }

    /** The same for the camera. */
    @Test fun a_camera_that_did_not_turn_off_is_not_shown_as_off() {
        val engine = Recorder(turnsOff = false)
        val m = CallModel(Samples.talk(), engine, 2, "Ada Okafor", video = true, callId = null)
        m.toggleCamera()
        assertTrue(m.ui.value.camera)
        assertEquals("Could not turn the camera off", m.ui.value.problem)
        m.problemSaid()
        engine.turnsOff = true
        m.toggleCamera()
        assertFalse(m.ui.value.camera)
        assertEquals(null, m.ui.value.problem)
        m.hangUp()
    }

    /** Ended by someone else, the screen says so before it closes; the
     *  person's own hang-up closes it at once. */
    @Test fun an_end_from_elsewhere_is_not_the_persons_own() {
        val m = CallModel(Samples.talk(), Recorder(), 2, "Ada Okafor", video = false, callId = null)
        m.hangUp()
        assertTrue(m.ui.value.endedHere)
        val engine = Recorder()
        val lost = CallModel(Samples.talk(), engine, 2, "Ada Okafor", video = false, callId = null)
        engine.onLost()
        assertFalse(lost.ui.value.endedHere)
    }

    /** A camera that cannot start is shown off; the call goes on. */
    @Test fun a_camera_that_fails_is_shown_off() {
        val engine = Recorder()
        val m = CallModel(Samples.talk(), engine, 2, "Ada Okafor", video = true, callId = null)
        assertTrue(m.ui.value.camera)
        engine.onCameraFailed()
        assertFalse(m.ui.value.camera)
        assertTrue(m.ui.value.phase !is CallPhase.Ended)
    }

    /** The buttons show what the microphone and the camera are, not what was
     *  asked of them. */
    @Test fun a_camera_and_a_microphone_that_do_not_start_are_shown_off() {
        val engine = Recorder(works = false)
        val m = CallModel(Samples.talk(), engine, 2, "Ada Okafor", video = false, callId = null, microphone = false)
        assertEquals("joined muted: not allowed yet", false, engine.microphoneAtJoin)
        m.toggleCamera()
        m.toggleMicrophone()
        assertEquals(listOf("camera true", "mic true"), engine.asked.takeLast(2))
        assertFalse(m.ui.value.camera || m.ui.value.microphone)
        // Allowed now.
        engine.works = true
        m.setCamera(true)
        m.setMicrophone(true)
        assertTrue(m.ui.value.camera && m.ui.value.microphone)
        m.hangUp()
    }

    /** Over is told the moment it is over: before Hearth answered the
     *  hang-up and before "Call ended" leaves the screen, so the next call
     *  can ring. That Hearth was told comes after, and once. */
    @Test fun over_is_told_at_once_and_told_once_hearth_knows() {
        val hangingUp = CompletableDeferred<Unit>()
        val heard = ArrayList<String>()
        val m = CallModel(Told(Samples.talk(), hangingUp = hangingUp), Recorder(), 2, "Ada", video = false, callId = null,
            onOver = { heard += "over at once=$it" }, onTold = { heard += "told" })
        m.hangUp()
        m.hangUp()
        assertEquals(listOf("over at once=true"), heard)
        hangingUp.complete(Unit)
        assertEquals(listOf("over at once=true", "told"), heard)

        heard.clear()
        val told = Told(Samples.talk())
        CallModel(told, Recorder(), 2, "Ada", video = false, callId = 77, onOver = { heard += "over at once=$it" }, onTold = { heard += "told" })
        told.events.tryEmit(TalkEvent.CallChanged(2, 77, active = false))
        assertEquals("the screen says Call ended first", listOf("over at once=false", "told"), heard)
    }

    /** Hung up before Hearth gave the call: told only once it was given back. */
    @Test fun a_hang_up_before_the_ticket_is_told_when_the_ticket_went_back() {
        val ticket = CompletableDeferred<Unit>()
        val told = Told(Samples.talk(), ticket)
        var known = false
        val m = CallModel(told, Recorder(), 2, "Ada", video = false, callId = null, onTold = { known = true })
        m.hangUp()
        assertFalse(known)
        ticket.complete(Unit)
        assertEquals(listOf("hung up"), told.said)
        assertTrue(known)
    }

    /** A call is placed once, whatever the person presses after: ending it
     *  asks Hearth for no other. */
    @OptIn(kotlinx.coroutines.ExperimentalCoroutinesApi::class)
    @Test fun ending_a_call_never_starts_another() {
        var started = 0
        val talk = Samples.talk()
        val counting = object : TalkService by talk {
            override suspend fun startCall(roomId: Long, video: Boolean): CallJoin { started++; return talk.startCall(roomId, video) }
        }
        val m = CallModel(counting, Recorder(), 2, "Ada", video = false, callId = null)
        repeat(3) { m.hangUp(); m.toggleMicrophone(); m.toggleCamera() }
        main.dispatcher.scheduler.advanceTimeBy(60_000)
        assertEquals(1, started)
    }

    @Test fun an_ordinary_phone_call_holds_it_and_gives_it_back() {
        val engine = Recorder()
        val m = CallModel(Samples.talk(), engine, 2, "Ada", video = false, callId = 77)
        m.hold(true)
        m.hold(true)
        assertTrue(m.ui.value.held && m.ui.value.microphone)
        m.hold(false)
        assertFalse(m.ui.value.held)
        assertEquals(listOf("held true", "held false"), engine.asked.takeLast(2))
        m.hangUp()
    }

    /** A voice call leaves the sound where the phone has it (a headset, the
     *  car); the screen follows the system's word. */
    @Test fun the_sound_stays_where_the_phone_has_it() {
        val engine = Recorder()
        val m = CallModel(Samples.talk(), engine, 2, "Ada", video = false, callId = 77)
        assertTrue(engine.asked.none { it.startsWith("sound") || it == "prefer speaker" })
        engine.now.value = CallAudio(CallRoute.Bluetooth, listOf(CallRoute.Earpiece, CallRoute.Speaker, CallRoute.Bluetooth), "Car")
        assertEquals(CallRoute.Bluetooth, m.ui.value.audio?.route)
        assertFalse(m.ui.value.speaker)
        m.route(CallRoute.Speaker)
        assertTrue(m.ui.value.speaker)
        m.hangUp()
    }

    @Test fun a_failed_connect_ends_with_its_reason() {
        val m = CallModel(Samples.talk(), Recorder(fail = true), 2, "Ada Okafor", video = false, callId = null)
        assertEquals(CallPhase.Ended("no route"), m.ui.value.phase)
    }

    @Test fun reconnecting_is_said_while_nothing_arrives_and_while_livekit_mends() {
        val engine = Recorder()
        var clock = 0L
        val m = CallModel(Samples.talk(), engine, 2, "Ada Okafor", video = false, callId = null, clock = { clock })
        suspend fun at(ms: Long, bytes: Long?) {
            clock = ms
            engine.bytes = bytes
            m.checkMedia()
        }
        kotlinx.coroutines.runBlocking {
            at(0, 100)
            at(1_000, 200)
            at(3_000, 200)
            assertFalse(m.ui.value.reconnecting)
            at(3_500, 200)
            assertTrue("2.5 s of nothing", m.ui.value.reconnecting)
            at(4_000, 260)
            assertFalse("media again", m.ui.value.reconnecting)
            // Nothing expected (everyone silent): never said.
            at(10_000, null)
            at(20_000, null)
            assertFalse(m.ui.value.reconnecting)
        }
        // LiveKit's own word, whatever the bytes say.
        engine.reconnecting.value = true
        assertTrue(m.ui.value.reconnecting)
        engine.reconnecting.value = false
        assertFalse(m.ui.value.reconnecting)
    }

    @Test fun a_group_call_keeps_places_and_brings_the_speaker_to_the_first_page() {
        val engine = Recorder()
        val m = CallModel(Samples.talk(), engine, 1, "Family", video = false, callId = null)
        val five = (1..5).map { CallPerson("p$it", "P$it", video = false) }
        engine.people.value = five
        assertEquals(listOf("p1", "p2", "p3", "p4", "p5"), m.ui.value.people.map { it.id })
        // p5 (page two) speaks: on page one now, in the place of who spoke
        // longest ago (p2 spoke at 5, the others never: p1, the first of them).
        engine.people.value = five.map {
            when (it.id) {
                "p2" -> it.copy(lastSpokeAtMs = 5)
                "p5" -> it.copy(speaking = true, lastSpokeAtMs = 9)
                else -> it
            }
        }
        assertEquals(listOf("p5", "p2", "p3", "p4", "p1"), m.ui.value.people.map { it.id })
        // They stop: nothing moves. Someone leaves, someone comes: the
        // rest keep their places, the newcomer at the end.
        engine.people.value = engine.people.value.map { it.copy(speaking = false) }.filter { it.id != "p3" } + CallPerson("p6", "P6", video = true)
        assertEquals(listOf("p5", "p2", "p4", "p1", "p6"), m.ui.value.people.map { it.id })
    }

    @Test fun an_answered_call_never_rings_here() {
        val m = CallModel(Samples.talk(), Recorder(), 2, "Ada Okafor", video = false, callId = 77)
        assertEquals(CallPhase.Calling, m.ui.value.phase)
        assertFalse(m.ui.value.ringing)
    }

    @OptIn(kotlinx.coroutines.ExperimentalCoroutinesApi::class)
    @Test fun a_direct_call_rings_out_and_ends_a_groups_stays_open() {
        val direct = CallModel(Samples.talk(), Recorder(), 2, "Ada Okafor", video = false, callId = null, endsUnanswered = true, ringForMs = 1_000)
        val group = CallModel(Samples.talk(), Recorder(), 1, "Family", video = false, callId = null, ringForMs = 1_000)
        assertTrue(direct.ui.value.ringing && group.ui.value.ringing)
        main.dispatcher.scheduler.advanceTimeBy(1_001)
        main.dispatcher.scheduler.runCurrent()
        assertEquals(CallPhase.Ended(CallModel.NO_ANSWER), direct.ui.value.phase)
        assertFalse(direct.ui.value.ringing)
        assertEquals("the tone stops; the call stays for whoever comes", CallPhase.Calling, group.ui.value.phase)
        assertFalse(group.ui.value.ringing)
        group.hangUp()
    }

    @Test fun declining_or_ending_stops_the_ring() {
        val talk = Samples.talk()
        val m = CallModel(talk, Recorder(), 2, "Ada Okafor", video = false, callId = null)
        assertTrue(m.ui.value.ringing)
        m.hangUp()
        assertFalse(m.ui.value.ringing)
    }

    @Test fun durations() {
        assertEquals("0:42", CallModel.duration(42))
        assertEquals("12:48", CallModel.duration(768))
        assertEquals("1:02:05", CallModel.duration(3725))
    }
}
