package com.danvics.hearth.talk.samples

import android.content.Context
import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import com.danvics.hearth.talk.call.CallEngine
import com.danvics.hearth.talk.call.CallPerson
import com.danvics.hearth.talk.call.CallVideo
import com.danvics.hearth.talk.model.CallJoin
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * The test builds' call engine for the sample calls: connects at once and
 * draws the mockups' video stills (design/talk-samples video_ada and
 * video_me) where LiveKit would draw the cameras, so the call screen and
 * its controls are pictured and tested with no LiveKit server. A group's
 * call has five others (two pages of the grid), the last of them
 * speaking, so the grid brings them onto the first page.
 */
class SampleCall(private val context: Context, private val group: (roomId: Long) -> Boolean = { false }) : CallEngine, CallVideo {
    private val remote = MutableStateFlow(false)
    override val remoteVideo: StateFlow<Boolean> = remote
    private val others = MutableStateFlow<List<CallPerson>>(emptyList())
    override val people: StateFlow<List<CallPerson>> = others
    override val reconnecting: StateFlow<Boolean> = MutableStateFlow(false)
    private var video = false
    private var bytes = 0L
    override var onLost: () -> Unit = {}

    override suspend fun connect(join: CallJoin, video: Boolean) {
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
    }
    /** Media always arriving: a sample call never says Reconnecting. */
    override suspend fun receivedBytes(): Long = ++bytes
    override fun setMicrophone(on: Boolean) = Unit
    override fun setCamera(on: Boolean) = Unit
    override fun flipCamera() = Unit
    override fun setSpeaker(on: Boolean) = Unit
    override fun rekey(key: ByteArray, index: Int) = Unit
    override suspend fun leave() {
        remote.value = false
        others.value = emptyList()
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
