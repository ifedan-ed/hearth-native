package com.danvics.hearth.links

import android.webkit.WebView
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import com.danvics.hearth.R
import com.danvics.hearth.shared.R as SharedR
import java.util.UUID
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull

/** The page is still saving, could not confirm a save, or predates the bridge. */
private enum class Notice { Saving, Failed, Older }

/** Both Back controls leave through here, for a kept editor and for a fresh
 *  one. A public link can show Office without changing its address. A link
 *  that [ask]s leaves the same way, but always closes the whole screen
 *  ([close]), never a step back in the page's own history. */
@Composable
internal fun officeBack(place: WebPlace, back: (() -> Unit)?, close: (() -> Unit)?, ask: LeaveAsk): (() -> Unit)? {
    val path = place.path
    if (back == null || !mayHostOffice(path)) {
        if (close != null) OnLeaveAsked(ask, leave = close)
        return back
    }
    val goBack by rememberUpdatedState(back)
    val goAway by rememberUpdatedState(close)
    // Which of the two the attempt under way (and its Retry) is for.
    var away by remember(place, path) { mutableStateOf(false) }
    fun leave() { (if (away) goAway else goBack)?.invoke() }
    var pending by remember(place, path) { mutableStateOf<UUID?>(null) }
    var notice by remember(place, path) { mutableStateOf<Notice?>(null) }
    fun cancel() { pending = null; notice = null }
    fun request() { notice = null; pending = UUID.randomUUID() }
    if (close != null) {
        OnLeaveAsked(ask, ready = pending == null && notice == null) {
            away = true
            request()
        }
    }

    pending?.let { id ->
        // Most closes finish before the progress dialog appears.
        LaunchedEffect(id) {
            delay(300)
            if (pending == id) notice = Notice.Saving
        }
        LaunchedEffect(id) {
            val reply = place.view.saveBeforeLeaving(id)
            if (pending != id || path != place.path) return@LaunchedEffect
            cancel()
            when (reply) {
                "1" -> leave()
                "2" -> notice = Notice.Older
                else -> notice = Notice.Failed
            }
        }
    }

    notice?.let { state ->
        AlertDialog(
            onDismissRequest = ::cancel,
            text = { Text(stringResource(when (state) {
                Notice.Saving -> R.string.office_close_saving
                Notice.Failed -> R.string.office_close_failed
                Notice.Older -> R.string.office_close_older
            })) },
            confirmButton = {
                when (state) {
                    Notice.Saving -> Unit
                    Notice.Failed -> TextButton(onClick = ::request, modifier = Modifier.testTag("office-close-retry")) {
                        Text(stringResource(R.string.retry))
                    }
                    Notice.Older -> TextButton(onClick = { cancel(); leave() }) {
                        Text(stringResource(R.string.office_close_leave))
                    }
                }
            },
            dismissButton = {
                TextButton(onClick = ::cancel, modifier = Modifier.testTag("office-close-cancel")) {
                    Text(stringResource(SharedR.string.cancel))
                }
            },
        )
    }
    return {
        if (pending == null && notice == null) {
            away = false
            request()
        }
    }
}

/** evaluateJavascript returns immediately for a Promise. Each call writes to
 *  its own result so a late answer after Cancel cannot complete a retry.
 *  No Java object is exposed to the page or its frames. */
private suspend fun WebView.saveBeforeLeaving(id: UUID): String? {
    suspend fun evaluate(script: String): String? = suspendCancellableCoroutine { wait ->
        evaluateJavascript(script) { if (wait.isActive) wait.resume(it) }
    }
    return try {
        withTimeoutOrNull(17_000) {
            var answer = evaluate("""
                (() => {
                    if (typeof window.hearthOfficeClose === 'undefined')
                        return document.querySelector('.office-stage') ? 2 : 1
                    const attempt = window.__hearthOfficeExit = {id:'$id', answer:0}
                    Promise.resolve().then(() => window.hearthOfficeClose()).then(
                        ok => { attempt.answer = ok === true ? 1 : -1 },
                        () => { attempt.answer = -1 })
                    return 0
                })()
            """.trimIndent())
            while (answer == "0") {
                delay(100)
                answer = evaluate("window.__hearthOfficeExit && window.__hearthOfficeExit.id === '$id' ? window.__hearthOfficeExit.answer : -1")
            }
            answer
        }
    } catch (e: CancellationException) {
        throw e
    } catch (_: RuntimeException) {
        null
    }
}
