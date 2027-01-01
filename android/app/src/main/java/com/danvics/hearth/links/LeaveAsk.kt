package com.danvics.hearth.links

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState

/**
 * A link opened while a document is on screen asks that document to save
 * and close, so the link's page shows at once instead of after the
 * person's next Back. Each link asks once ([taken]): a document that has
 * to stay (a failed save, a question to answer) keeps the link waiting
 * and is not asked again and again.
 */
class LeaveAsk(val asked: Boolean, val taken: () -> Unit)

@Composable
internal fun LinkModel.leaveAsk(): LeaveAsk {
    val asked by leaving.collectAsState()
    return LeaveAsk(asked, this::leaveTaken)
}

/** Runs [leave] when a link asks, once the screen is [ready] to go. */
@Composable
internal fun OnLeaveAsked(ask: LeaveAsk, ready: Boolean = true, leave: () -> Unit) {
    val go by rememberUpdatedState(leave)
    LaunchedEffect(ask.asked, ready) {
        if (ask.asked && ready) {
            ask.taken()
            go()
        }
    }
}
