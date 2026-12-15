package com.danvics.hearth.notes

import com.danvics.hearth.core.CoreException
import kotlinx.coroutines.delay

/** How long after an open page's run ends it is started again. */
const val PAGE_RUN_PAUSE_MS = 2_000L

/**
 * An open page's work for as long as the page is open: [run] is the
 * core's `NoteEditor.run`. It ends before the page is closed only on a
 * refusal (Hearth being out of reach never ends it), and the page is
 * still open and typed in then: without a run its edits would stay in
 * memory. So it is started again after [pauseMs], and once more after the
 * page was closed ([open] false) so what was typed meanwhile is sent; the
 * run after the close is the last.
 */
suspend fun runWhileOpen(pauseMs: Long = PAGE_RUN_PAUSE_MS, open: () -> Boolean, run: suspend () -> Unit) {
    while (true) {
        try {
            run()
        } catch (e: CoreException) {
            // The core kept the page on the device before answering.
        }
        if (!open()) return
        delay(pauseMs)
    }
}
