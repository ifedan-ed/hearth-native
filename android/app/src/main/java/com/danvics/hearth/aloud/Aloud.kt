package com.danvics.hearth.aloud

import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.ReaderBook
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File

/**
 * The process's read aloud: at most one book read at a time, outliving
 * the reader's screen (the screen turned off, another app in front) and
 * driven from the reader, the media notification and the lock screen
 * alike (through [AloudService]'s session).
 */
object Aloud {
    /** The app's main thread: the player's moves and the engine's word. */
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    private val player = MutableStateFlow<ReadAloudPlayer?>(null)

    /** The run, if one is going. */
    val current: ReadAloudPlayer? get() = player.value

    /** Where read aloud is (null: none). */
    @OptIn(ExperimentalCoroutinesApi::class)
    val state: StateFlow<AloudState?> = player
        .flatMapLatest { it?.state ?: flowOf(null) }
        .stateIn(scope, SharingStarted.Eagerly, null)

    /** The reader's controller of the session: binding it starts the
     *  service (and with it the notification) while the reader is shown. */
    private var controller: com.google.common.util.concurrent.ListenableFuture<MediaController>? = null

    /**
     * Reads [book] aloud from [offset] in [chapter], replacing any other
     * run, with the media session and its notification.
     */
    fun start(context: Context, core: HearthInterface, book: ReaderBook, chapter: Long, offset: UInt, onProblem: (CoreException) -> Unit) {
        val app = context.applicationContext
        val running = player.value
        if (running != null && running.state.value.fileId == book.fileId && !running.state.value.ended) {
            // The same book: from the new place.
            running.start(chapter, offset, onProblem)
            return
        }
        running?.release()
        val p = try {
            ReadAloudPlayer(core, book.fileId, book.title, book.author, book.language, SpeechEngines.make(app), scope)
        } catch (e: CoreException) {
            onProblem(e)
            return
        }
        player.value = p
        connect(app)
        p.start(chapter, offset, onProblem)
        scope.launch { p.cover(withContext(Dispatchers.IO) { coverBytes(core, book.path) }) }
    }

    /** Ends read aloud (the reader closed, Stop pressed). */
    fun stop() {
        player.value?.release()
        player.value = null
        controller?.let { MediaController.releaseFuture(it) }
        controller = null
    }

    /** Binds the session's service, which shows the notification. */
    private fun connect(app: Context) {
        if (controller != null) return
        controller = MediaController.Builder(app, SessionToken(app, ComponentName(app, AloudService::class.java))).buildAsync()
    }

    /** The cover, small, as JPEG bytes for the media session's artwork. */
    private suspend fun coverBytes(core: HearthInterface, path: String): ByteArray? = try {
        core.thumbnail(path, COVER_PX.toUInt())?.let { f ->
            val bmp = BitmapFactory.decodeFile(File(f).path) ?: return null
            ByteArrayOutputStream().use { out ->
                bmp.compress(Bitmap.CompressFormat.JPEG, 85, out)
                out.toByteArray()
            }
        }
    } catch (e: CoreException) {
        null
    }

    /** The cover's size for the notification and the lock screen. */
    private const val COVER_PX = 512
}
