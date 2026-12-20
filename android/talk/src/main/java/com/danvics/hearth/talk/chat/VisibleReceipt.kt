package com.danvics.hearth.talk.chat

import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.lifecycle.compose.LifecycleResumeEffect
import kotlinx.coroutines.launch

/** The reversed column lays out rows behind the header and composer.
 *  Count a bubble when half of it (or half the viewport for a long
 *  message) is in the clear. Only examine the rows on screen. */
@Composable
internal fun VisibleReceipt(model: ChatModel, items: List<ChatItem>, list: LazyListState) {
    val latest by rememberUpdatedState(items)
    val visible by remember(list) {
        derivedStateOf {
            if (list.isScrollInProgress) return@derivedStateOf null
            val layout = list.layoutInfo
            val start = layout.viewportStartOffset + layout.beforeContentPadding
            val end = layout.viewportEndOffset - layout.afterContentPadding
            if (end <= start) return@derivedStateOf null
            val lines = latest
            layout.visibleItemsInfo.maxOfOrNull { row ->
                // A new batch can land a frame before its layout.
                val bubble = lines.getOrNull(lines.lastIndex - row.index) as? ChatItem.Bubble
                    ?: return@maxOfOrNull 0L
                val overlap = minOf(end, row.offset + row.size) - maxOf(start, row.offset)
                if (row.key == bubble.id && row.size > 0 && overlap * 2 >= minOf(row.size, end - start)) {
                    bubble.message.seq
                } else 0L
            }?.takeIf { it > 0 }
        }
    }
    val seq = visible ?: return
    val scope = rememberCoroutineScope()
    LifecycleResumeEffect(model, seq) {
        val receipt = scope.launch { model.readVisible(seq) }
        onPauseOrDispose { receipt.cancel() }
    }
}
