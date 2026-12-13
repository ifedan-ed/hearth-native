package com.danvics.hearth.copilot

import androidx.compose.foundation.lazy.LazyListLayoutInfo

/**
 * The web's rule for following a chat's end as an answer is written
 * (Thread.tsx), with its numbers, so the three platforms behave alike
 * (Apple: CopilotView.swift's ChatFollow): the chat follows only while
 * the person is at the end, within [NEAR_DP]; any move up by their hand
 * stops it until they come back near the end or tap Jump to latest.
 * Programmatic scrolls and layout never reach it: on Android only the
 * person's drags and flings arrive through nested scrolling.
 */
internal class ChatFollow {
    /** How much of a move up has added up since the last one counted: a
     *  slow drag moves under a pixel a frame and would go unseen frame by
     *  frame. */
    private var drift = 0f

    /**
     * Whether the chat follows after the person moved it by [dy] (nested
     * scrolling's consumed y: above 0 toward its start), with [below]
     * pixels of it below the view after the move and [near] the
     * threshold in pixels. A move up of more than a pixel stops it unless
     * the end is still in view; a move down that ends within [near] of the
     * end starts it again; anything else leaves [follows] as it was.
     */
    fun follows(follows: Boolean, dy: Float, below: Float, near: Float): Boolean {
        if (dy > 0f) {
            drift += dy
            if (drift <= 1f) return follows
            drift = 0f
            return if (below > 1f) false else follows
        }
        if (dy < 0f) {
            drift = 0f
            if (below <= near) return true
        }
        return follows
    }

    companion object {
        /** How near the end counts as at it: the web's 40 px, in dp. */
        const val NEAR_DP = 40
    }
}

/** How many pixels of the list lie below its view (0 or less: its end is
 *  in view; the largest float while its last item is not laid out). */
internal fun LazyListLayoutInfo.below(): Float {
    val last = visibleItemsInfo.lastOrNull() ?: return 0f
    if (last.index != totalItemsCount - 1) return Float.MAX_VALUE
    return (last.offset + last.size - (viewportEndOffset - afterContentPadding)).toFloat()
}
