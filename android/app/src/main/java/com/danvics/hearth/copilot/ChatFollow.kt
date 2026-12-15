package com.danvics.hearth.copilot

import androidx.compose.foundation.lazy.LazyListLayoutInfo
import androidx.compose.foundation.lazy.LazyListState

/**
 * The web's rule for following a chat's end as an answer is written
 * (Thread.tsx), with its numbers (the Apple app's port is not in yet:
 * docs/todo.md, "Copilot follow on Apple"): the chat follows only while the person
 * is at the end, within [NEAR_DP]; any move up stops it until they come
 * back near the end or tap Jump to latest. It reads the list's position
 * after each layout, so every way of scrolling counts the same: a drag, a
 * fling, TalkBack's scroll, a test's.
 */
internal class ChatFollow {
    /** Where the list was at the last layout: its first item shown and how
     *  far into it. */
    private var was = Place(0, 0)

    /** A position in the list: [index] of the first item shown, [offset]
     *  pixels into it. */
    data class Place(val index: Int, val offset: Int) : Comparable<Place> {
        override fun compareTo(other: Place): Int =
            if (index != other.index) index.compareTo(other.index) else offset.compareTo(other.offset)
    }

    /**
     * Whether the chat follows with the list now at [now], [below] pixels
     * of it below the view and [near] the threshold in pixels. A move up
     * stops it unless the end is still in view (the list only got shorter
     * at its end: the keyboard put away, a row taken off its foot); a move
     * down that ends within [near] of the end starts it again; anything
     * else (words below, the keyboard shown) leaves [follows] as it was.
     * Items put in above keep the one shown (the list is keyed), which
     * reads as a move down, never up.
     */
    fun follows(follows: Boolean, now: Place, below: Float, near: Float): Boolean {
        val before = was
        was = now
        return when {
            now < before -> if (below > 1f) false else follows
            now > before && below <= near -> true
            else -> follows
        }
    }

    companion object {
        /** How near the end counts as at it: the web's 40 px, in dp. */
        const val NEAR_DP = 40
    }
}

/** The list's position as [ChatFollow] reads it. */
internal val LazyListState.place get() = ChatFollow.Place(firstVisibleItemIndex, firstVisibleItemScrollOffset)

/** How many pixels of the list lie below its view (0 or less: its end is
 *  in view; the largest float while its last item is not laid out). */
internal fun LazyListLayoutInfo.below(): Float {
    val last = visibleItemsInfo.lastOrNull() ?: return 0f
    if (last.index != totalItemsCount - 1) return Float.MAX_VALUE
    return (last.offset + last.size - (viewportEndOffset - afterContentPadding)).toFloat()
}
