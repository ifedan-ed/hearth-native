package com.danvics.hearth.talk.samples

import android.content.Context
import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import com.danvics.hearth.core.BoardPoint
import com.danvics.hearth.core.CallBoard
import com.danvics.hearth.talk.call.CallEngine
import com.danvics.hearth.talk.call.CallPerson
import com.danvics.hearth.talk.call.CallPacket
import com.danvics.hearth.talk.call.CallTopic
import com.danvics.hearth.talk.call.CallVideo
import com.danvics.hearth.talk.call.ScreenConsent
import com.danvics.hearth.talk.model.CallJoin
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * The test builds' call engine for the sample calls: connects at once and
 * draws the mockups' video stills (design/talk-samples video_ada and
 * video_me) where LiveKit would draw the cameras, so the call screen and
 * its controls are pictured and tested with no LiveKit server. A group's
 * call has five others (two pages of the grid), the last of them
 * speaking, so the grid brings them onto the first page.
 * With [breakout] (a sample split call), Hearth's word that the plan
 * changed comes after joining, and the breakout room's whiteboard and a
 * host's broadcast after the move, in the web's packets.
 * The other side has a whiteboard of its own ([otherBoard]): it takes what
 * the person draws, and adds a circle when they open the board.
 */
class SampleCall(
    private val context: Context,
    private val breakout: Int = 0,
    private val group: (roomId: Long) -> Boolean = { false },
    /** A direct call's other side joins after this long (ms): 0 at once;
     *  longer lets the caller's Calling and ringback be seen (TalkFlowTest). */
    private val answerAfterMs: Long = 0,
) : CallEngine, CallVideo {
    private val remote = MutableStateFlow(false)
    override val remoteVideo: StateFlow<Boolean> = remote
    private val others = MutableStateFlow<List<CallPerson>>(emptyList())
    override val people: StateFlow<List<CallPerson>> = others
    override val reconnecting: StateFlow<Boolean> = MutableStateFlow(false)
    private val packets = MutableSharedFlow<CallPacket>(replay = 8)
    override val received: SharedFlow<CallPacket> = packets
    private var video = false
    private var bytes = 0L

    /** The board as the other side has it (TalkFlowTest reads it). */
    val otherBoard = CallBoard()

    init {
        last = this
    }
    override var onLost: () -> Unit = {}
    override var onCameraFailed: () -> Unit = {}
    private var answering: kotlinx.coroutines.Job? = null

    override suspend fun connect(join: CallJoin, microphone: Boolean, video: Boolean) {
        this.video = video
        remote.value = video
        others.value = if (group(join.roomId)) {
            listOf(
                CallPerson("s1", "Mum", video = video, lastSpokeAtMs = 1),
                CallPerson("s2", "Chidi Obi", video = false),
                CallPerson("s3", "Bisi Lawal", video = video),
                CallPerson("s4", "Sam Adeyemi", video = false),
                CallPerson("s5", "Tolu Bello", video = false, speaking = true, lastSpokeAtMs = 2),
            )
        } else {
            emptyList()
        }
        // A direct call's other side answers (at once, or after a while:
        // the caller is Calling and hears the ringback meanwhile).
        if (!group(join.roomId)) {
            answering = kotlinx.coroutines.MainScope().launch {
                kotlinx.coroutines.delay(answerAfterMs)
                others.value = listOf(CallPerson("ada", "Ada Okafor", video = video))
            }
        }
        if (breakout > 0) packets.emit(CallPacket(CallTopic.BREAKOUTS, """{"v":1}""".toByteArray(), false))
    }

    /** Media always arriving: a sample call never says Reconnecting. */
    override suspend fun receivedBytes(): Long = ++bytes

    override suspend fun move(url: String, token: String) {
        if (breakout == 0 || !url.endsWith("-r$breakout")) return
        packets.emit(CallPacket(CallTopic.BOARD, BOARD.toByteArray(), true))
        packets.emit(CallPacket(CallTopic.SAY, """{"text":"Five minutes left","at":1}""".toByteArray(), false))
    }

    override suspend fun send(data: ByteArray, topic: String, to: String?) {
        if (topic != CallTopic.BOARD) return
        val had = otherBoard.scene().shown
        otherBoard.take(data)
        if (had || !otherBoard.scene().shown) return
        otherBoard.begin("ellipse", "#1971c2", BoardPoint(200.0, 60.0))
        otherBoard.extend(listOf(BoardPoint(300.0, 130.0)))
        otherBoard.finish()
        otherBoard.outgoing().forEach { packets.emit(CallPacket(CallTopic.BOARD, it, true, "ada")) }
    }
    override fun first(asker: String) = true
    override suspend fun setMicrophone(on: Boolean) = on
    override suspend fun setCamera(on: Boolean) = on
    override fun flipCamera() = Unit
    private val screen = MutableStateFlow(false)
    override val sharing: StateFlow<Boolean> = screen
    override val shares: StateFlow<Set<String>> = MutableStateFlow(emptySet())
    override suspend fun shareScreen(consent: ScreenConsent): Boolean = true.also { screen.value = it }
    override fun stopSharing() { screen.value = false }
    override fun setHeld(held: Boolean) = Unit
    override fun rekey(key: ByteArray, index: Int) = Unit
    override suspend fun leave() {
        answering?.cancel()
        remote.value = false
        others.value = emptyList()
    }

    companion object {
        /** The call made last. */
        var last: SampleCall? = null
            private set

        /** A breakout room's board as the web sends it: a box, a pen
         *  stroke and a word. */
        private const val BOARD = """{"t":"e","els":[
{"id":"b1","type":"rectangle","version":2,"versionNonce":11,"index":"a0","x":40,"y":40,"width":260,"height":150,"angle":0,"strokeColor":"#1971c2","backgroundColor":"#a5d8ff","strokeWidth":2},
{"id":"b2","type":"freedraw","version":5,"versionNonce":12,"index":"a1","x":60,"y":240,"width":220,"height":60,"angle":0,"strokeColor":"#e03131","backgroundColor":"transparent","strokeWidth":2,"points":[[0,30],[40,0],[80,50],[120,10],[160,60],[220,20]]},
{"id":"b3","type":"text","version":1,"versionNonce":13,"index":"a2","x":70,"y":95,"width":200,"height":36,"angle":0,"strokeColor":"#1e1e1e","backgroundColor":"transparent","strokeWidth":1,"text":"Ideas","fontSize":28}
]}"""
    }

    @Composable
    override fun Remote(modifier: Modifier) = Still("video_ada.png", modifier)

    @Composable
    override fun Person(id: String, modifier: Modifier) = Still("video_ada.png", modifier)

    @Composable
    override fun Self(modifier: Modifier) = Still("video_me.png", modifier)

    @Composable
    private fun Still(name: String, modifier: Modifier) {
        val bitmap = remember(name) { context.assets.open(name).use { android.graphics.BitmapFactory.decodeStream(it) }.asImageBitmap() }
        // Head and shoulders, as the mockups frame a self-view.
        Image(bitmap, null, modifier, contentScale = ContentScale.Crop, alignment = androidx.compose.ui.Alignment.BottomCenter)
    }
}
