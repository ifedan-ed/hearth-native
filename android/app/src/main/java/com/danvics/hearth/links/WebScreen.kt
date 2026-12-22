package com.danvics.hearth.links

import com.danvics.hearth.app.coreCall
import com.danvics.hearth.shared.R as SharedR
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import com.danvics.hearth.R
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.WebTicket
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.HearthTopBar

/**
 * An area not native yet, at [next] (a path of Hearth's web app), as the
 * web place [key] of [views]: the first visit asks the core for a
 * one-time web ticket and posts it to Hearth's exchange, which signs the
 * view in and lands on [next]; later visits show the page as it was left.
 * The bar names the area ([title]); with [followsPage] (a file's page,
 * which can move to another file by itself: the kept Office page, a
 * link) it follows the page's own title once the page sets one.
 */
@Composable
fun WebScreen(
    core: HearthInterface,
    views: WebViews,
    key: String,
    next: String,
    title: String,
    onBack: (() -> Unit)?,
    ask: LeaveAsk,
    pageHistory: Boolean = true,
    followsPage: Boolean = false,
    actions: @Composable RowScope.() -> Unit = {},
) {
    val place = views.place(key)
    val shown = if (followsPage) PageTitle.shown(place.pageTitle) ?: title else title
    // The first visit's wait for a page (none when it was loaded ahead).
    LaunchedEffect(key) {
        if (!place.painted && place.paintSpan.isEmpty()) {
            // A library link's query can include a file name and revision.
            place.paintSpan = com.danvics.hearth.app.Timings.webPaint(key.substringBefore('?').substringBefore('#'))
            com.danvics.hearth.app.Timings.start(place.paintSpan)
        }
    }
    var problem by remember(key) { mutableStateOf<String?>(null) }
    var attempt by remember(key) { mutableStateOf(0) }
    LaunchedEffect(key, attempt) {
        try {
            openPlace(core, views, key, next)
        } catch (e: CoreException.Offline) {
            problem = ""
        } catch (e: CoreException) {
            problem = e.words()
        }
    }
    // With no page up yet there is nothing to save (WebPage asks the page).
    val pageShown = problem == null && !place.unreachable && place.started
    if (!pageShown && onBack != null) OnLeaveAsked(ask, leave = onBack)
    when {
        problem != null || place.unreachable -> Column(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
            HearthTopBar(title, onBack = onBack, lead = com.danvics.hearth.ui.LocalLeadButton.current, actions = actions)
            Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                EmptyState(R.drawable.ic_offline, problem.orEmpty().ifEmpty { stringResource(SharedR.string.error_offline) }, modifier = Modifier)
                TextButton(onClick = {
                    // A spent ticket cannot be posted a second time.
                    if (place.unreachable) views.drop(key)
                    problem = null
                    attempt++
                }, modifier = Modifier.testTag("web-retry")) { Text(stringResource(R.string.retry)) }
            }
        }
        place.started -> WebPage(shown, views, place, onBack, ask = ask, tag = "web-page", actions = actions, pageHistory = pageHistory)
        // The ticket is one quick request: the bar and the ground show
        // meanwhile, never a spinner on a blank screen.
        else -> Column(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
            HearthTopBar(title, onBack = onBack, lead = com.danvics.hearth.ui.LocalLeadButton.current, actions = actions)
        }
    }
}

/**
 * Starts the web place [key] at [next] if it has not started: a one-time
 * web ticket from the core, posted to Hearth's exchange in the place's
 * view, which signs it in and lands on [next]. Also used ahead of time,
 * so a main place's page is ready before it is first opened.
 */
suspend fun openPlace(core: HearthInterface, views: WebViews, key: String, next: String) {
    val place = views.place(key)
    if (place.started) return
    // One exchange signs every view in (WebViews.session): the first
    // place makes it; the others wait for it and load their page.
    val signing = views.session
    if (signing != null && kotlinx.coroutines.withTimeoutOrNull(SIGN_IN_WAIT_MS) { signing.await() } == true) {
        if (place.started) return
        views.attach(place)
        place.start { it.loadUrl(views.base + next) }
        return
    }
    val done = kotlinx.coroutines.CompletableDeferred<Boolean>()
    views.session = done
    val t: WebTicket = try {
        // Off a caller that may resume in place (see coreCall).
        coreCall { core.webTicket(next) }
    } catch (e: CoreException) {
        done.complete(false)
        if (views.session === done) views.session = null
        throw e
    }
    if (place.started) {
        done.complete(false)
        if (views.session === done) views.session = null
        return
    }
    views.base = Uri.parse(t.exchangeUrl).let { "${it.scheme}://${it.encodedAuthority}" }
    views.attach(place)
    place.finished = { ok ->
        done.complete(ok)
        // A sign-in that did not finish: the next place makes its own.
        if (!ok && views.session === done) views.session = null
    }
    val form = "ticket=" + Uri.encode(t.ticket) + "&next=" + Uri.encode(t.next)
    place.start { it.postUrl(t.exchangeUrl, form.toByteArray()) }
}

/**
 * Shows Hearth's [next] in the web place [key] (New note: Notes' new
 * page): loaded in its view when the place has started, else as its
 * first page through [openPlace].
 */
suspend fun goToPage(core: HearthInterface, views: WebViews, key: String, next: String) {
    val place = views.place(key)
    if (place.started && views.base.isNotEmpty()) place.view.loadUrl(views.base + next) else openPlace(core, views, key, next)
}

/** How long a place waits for the first place's sign-in before making
 *  its own (a slow network; the first place's page never loading). */
private const val SIGN_IN_WAIT_MS = 20_000L
