package com.danvics.hearth.aloud

import android.app.PendingIntent
import android.content.Intent
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.danvics.hearth.R
import com.danvics.hearth.reader.ReaderActivity
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * Read aloud's media session: a foreground service of the media playback
 * kind while it speaks (so it goes on with the screen off), with the
 * system's media notification (the book's title, author and cover; the
 * piece before, play or pause, the piece after) and the lock screen's and
 * headphones' controls, all through [AloudPlayer].
 */
@OptIn(UnstableApi::class)
class AloudService : MediaSessionService() {
    private var session: MediaSession? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    override fun onCreate() {
        super.onCreate()
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this).setChannelName(R.string.read_aloud_channel).build().apply {
                setSmallIcon(R.drawable.ic_read_aloud)
            },
        )
        val player = AloudPlayer(Looper.getMainLooper())
        val s = MediaSession.Builder(this, player).build()
        session = s
        scope.launch {
            var seen = false
            Aloud.state.collect { st ->
                player.changed()
                // The notification opens the book being read.
                if (st != null) {
                    seen = true
                    s.setSessionActivity(readerIntent(st.fileId, st.title))
                } else if (seen) {
                    // Read aloud ended (not just yet to begin): the service with it.
                    pauseAllPlayersAndStopSelf()
                }
            }
        }
    }

    private fun readerIntent(fileId: Long, title: String): PendingIntent = PendingIntent.getActivity(
        this, 0,
        ReaderActivity.intent(this, fileId, title).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    override fun onDestroy() {
        scope.cancel()
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }
}

/**
 * Read aloud as a media player for the session, over [Aloud]'s run. The
 * playlist is three items, the piece before, the piece read and the
 * piece after, with the one read in the middle: so the notification and
 * the lock screen always offer Previous and Next (a playlist of one
 * offers neither), each mapped to the run's previous and next piece.
 */
@OptIn(UnstableApi::class)
class AloudPlayer(looper: Looper) : SimpleBasePlayer(looper) {
    /** Aloud's state changed: the session reads [getState] again. */
    fun changed() = invalidateState()

    override fun getState(): State {
        val commands = Player.Commands.Builder().addAll(
            Player.COMMAND_PLAY_PAUSE, Player.COMMAND_STOP,
            Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
            Player.COMMAND_GET_CURRENT_MEDIA_ITEM, Player.COMMAND_GET_TIMELINE, Player.COMMAND_GET_METADATA,
            Player.COMMAND_RELEASE,
        ).build()
        val s = Aloud.state.value
        val b = State.Builder().setAvailableCommands(commands)
        if (s == null) return b.setPlaybackState(Player.STATE_IDLE).build()
        val meta = MediaMetadata.Builder()
            .setTitle(s.title)
            .setArtist(s.author.ifEmpty { null })
            .setDisplayTitle(s.title)
            .setSubtitle(s.author.ifEmpty { null })
            .apply { s.cover?.let { setArtworkData(it, MediaMetadata.PICTURE_TYPE_FRONT_COVER) } }
            .build()
        val items = listOf("before", "now", "after").map { uid ->
            MediaItemData.Builder("${s.fileId}-$uid")
                .setMediaItem(MediaItem.Builder().setMediaId("${s.fileId}-$uid").setMediaMetadata(meta).build())
                .setMediaMetadata(meta)
                .build()
        }
        return b.setPlaylist(items)
            .setCurrentMediaItemIndex(1)
            .setPlayWhenReady(s.playing, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
            .setPlaybackState(if (s.ended) Player.STATE_ENDED else Player.STATE_READY)
            .build()
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        Aloud.current?.let { if (playWhenReady) it.play() else it.pause() }
        return Futures.immediateVoidFuture()
    }

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
        val p = Aloud.current
        when {
            seekCommand == Player.COMMAND_SEEK_TO_NEXT || seekCommand == Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM || mediaItemIndex > 1 -> p?.next()
            seekCommand == Player.COMMAND_SEEK_TO_PREVIOUS || seekCommand == Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM || mediaItemIndex < 1 -> p?.previous()
        }
        return Futures.immediateVoidFuture()
    }

    override fun handleStop(): ListenableFuture<*> {
        Aloud.current?.pause()
        return Futures.immediateVoidFuture()
    }

    override fun handleRelease(): ListenableFuture<*> = Futures.immediateVoidFuture()
}
