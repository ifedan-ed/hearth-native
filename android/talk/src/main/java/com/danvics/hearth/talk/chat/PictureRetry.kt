package com.danvics.hearth.talk.chat

import com.danvics.hearth.core.CoreException
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/**
 * A chat's pictures (photos, stickers, GIFs, a link card's) as they come to
 * the screen: one that could not be fetched is asked for again while it is
 * shown, as the iPhone's Talk does (TalkKit/PictureLoad.swift).
 */
object PictureRetry {
    /** The pauses between the tries, in ms; the last one from then on. */
    private val PAUSES = listOf(1_000L, 2_000L, 4_000L, 8_000L, 15_000L, 30_000L)

    /**
     * The pause before the next try, after [tries] that failed before this
     * error [e]; null: it is left. Hearth's own no (removed, not found,
     * signed out) is not asked again; no connection and a busy Hearth are
     * waited out. Anything else (a file that does not open, a full device)
     * would be fetched whole each time, so it ends with the pauses.
     */
    fun pause(e: Throwable, tries: Int): Long? = when (e) {
        is CoreException.Offline -> PAUSES[minOf(tries, PAUSES.lastIndex)]
        is CoreException.Refused -> {
            val status = e.status.toInt()
            if (status >= 500 || status in listOf(408, 425, 429)) PAUSES[minOf(tries, PAUSES.lastIndex)] else null
        }
        is CoreException.SignedOut, is CoreException.Wiped, is CoreException.UpdateRequired -> null
        else -> PAUSES.getOrNull(tries)
    }

    /**
     * The file [fetch] gives, asked for until it is here; null when it is
     * left. The composable showing the picture cancels this as it leaves
     * the screen. A new [streams] (the connection is back) ends a pause at
     * once, and starts the pauses anew. [shown] returns once the app is in
     * front: behind another, nothing is asked for again.
     */
    suspend fun file(streams: StateFlow<Long>, shown: suspend () -> Unit, fetch: suspend () -> String): String? {
        var tries = 0
        while (true) {
            val stream = streams.value
            try {
                return fetch()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                val wait = pause(e, tries) ?: return null
                val back = withTimeoutOrNull(wait) { streams.first { it != stream } } != null
                tries = if (back) 0 else tries + 1
            }
            shown()
        }
    }
}
