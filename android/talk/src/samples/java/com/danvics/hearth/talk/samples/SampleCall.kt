package com.danvics.hearth.talk.samples

import android.content.Context
import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import com.danvics.hearth.talk.call.CallEngine
import com.danvics.hearth.talk.call.CallPacket
import com.danvics.hearth.talk.call.CallTopic
import com.danvics.hearth.talk.call.CallVideo
import com.danvics.hearth.talk.model.CallJoin
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * The test builds' call engine for the sample calls: connects at once and
 * draws the mockups' video stills (design/talk-samples video_ada and
 * video_me) where LiveKit would draw the cameras, so the call screen and
 * its controls are pictured and tested with no LiveKit server. With
 * [breakout] (a sample split call), Hearth's word that the plan changed
 * comes after joining, and the breakout room's whiteboard and a host's
 * broadcast after the move, in the web's packets.
 */
class SampleCall(private val context: Context, private val breakout: Int = 0) : CallEngine, CallVideo {
    private val remote = MutableStateFlow(false)
    override val remoteVideo: StateFlow<Boolean> = remote
    private val packets = MutableSharedFlow<CallPacket>(replay = 8)
    override val received: SharedFlow<CallPacket> = packets
    private var video = false

    override suspend fun connect(join: CallJoin, video: Boolean) {
        this.video = video
        remote.value = video
        if (breakout > 0) packets.emit(CallPacket(CallTopic.BREAKOUTS, """{"v":1}""".toByteArray(), false))
    }

    override suspend fun move(url: String, token: String) {
        if (breakout == 0 || !url.endsWith("-r$breakout")) return
        packets.emit(CallPacket(CallTopic.BOARD, BOARD.toByteArray(), true))
        packets.emit(CallPacket(CallTopic.SAY, """{"text":"Five minutes left","at":1}""".toByteArray(), false))
    }

    override suspend fun send(data: ByteArray, topic: String) = Unit
    override fun setMicrophone(on: Boolean) = Unit
    override fun setCamera(on: Boolean) = Unit
    override fun flipCamera() = Unit
    override fun setSpeaker(on: Boolean) = Unit
    override fun rekey(key: ByteArray, index: Int) = Unit
    override suspend fun leave() {
        remote.value = false
    }

    private companion object {
        /** A breakout room's board as the web sends it: a box, a pen
         *  stroke and a word. */
        const val BOARD = """{"t":"e","els":[
{"id":"b1","type":"rectangle","version":2,"versionNonce":11,"index":"a0","x":40,"y":40,"width":260,"height":150,"angle":0,"strokeColor":"#1971c2","backgroundColor":"#a5d8ff","strokeWidth":2},
{"id":"b2","type":"freedraw","version":5,"versionNonce":12,"index":"a1","x":60,"y":240,"width":220,"height":60,"angle":0,"strokeColor":"#e03131","backgroundColor":"transparent","strokeWidth":2,"points":[[0,30],[40,0],[80,50],[120,10],[160,60],[220,20]]},
{"id":"b3","type":"text","version":1,"versionNonce":13,"index":"a2","x":70,"y":95,"width":200,"height":36,"angle":0,"strokeColor":"#1e1e1e","backgroundColor":"transparent","strokeWidth":1,"text":"Ideas","fontSize":28}
]}"""
    }

    @Composable
    override fun Remote(modifier: Modifier) = Still("video_ada.png", modifier)

    @Composable
    override fun Self(modifier: Modifier) = Still("video_me.png", modifier)

    @Composable
    private fun Still(name: String, modifier: Modifier) {
        val bitmap = remember(name) { context.assets.open(name).use { android.graphics.BitmapFactory.decodeStream(it) }.asImageBitmap() }
        // Head and shoulders, as the mockups frame a self-view.
        Image(bitmap, null, modifier, contentScale = ContentScale.Crop, alignment = androidx.compose.ui.Alignment.BottomCenter)
    }
}
