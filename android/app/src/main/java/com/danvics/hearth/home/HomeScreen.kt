package com.danvics.hearth.home

import androidx.activity.compose.ReportDrawnWhen
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.FileList
import com.danvics.hearth.files.EntryRow
import com.danvics.hearth.files.FilesModel
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.SectionTitle
import com.danvics.hearth.ui.TopSearchBar

/** How many recent files Home lists before "See all": five, so the
 *  favourites start above the fold. */
private const val RECENT_ON_HOME = 5

/** How many favourites Home's card lists before "See all". */
private const val FAVOURITES_ON_HOME = 5

/**
 * Home, where the app opens (docs/design.md, "Home"), as Google's Drive
 * and Files open: the search bar at the top (the account's button at its
 * end), then plain lists of the recent files and the favourites (when
 * there are any), each under its heading with "See all", both in
 * Hearth's order. Making things (upload, scan, a folder, a note) is the
 * New button's. Everything is drawn from the device's cache first;
 * Hearth's answer follows.
 *
 * [filesAppTip] is a one-time tip pointing to Hearth in the system's
 * Files app (shown on the first Home only; the shell marks it seen as it
 * shows). [tasks] is Tasks' row, under the search, when the account has
 * Tasks. [offer] is a one-time card after sign-in (Hearth's contacts
 * and calendars on the device).
 *
 * [onOpen] opens a recent item (a folder in Files, a file in its viewer);
 * [onSeeAll] shows Files' Recent, [onSeeFavourites] its Favourites,
 * [onSearch] Files' search. [account] is the account's button.
 */
@Composable
fun HomeScreen(
    model: FilesModel,
    filesAppTip: Boolean,
    onFilesApp: () -> Unit,
    onDismissFilesApp: () -> Unit,
    onOpen: (FileEntry) -> Unit,
    onSeeAll: () -> Unit,
    onSeeFavourites: () -> Unit,
    onSearch: () -> Unit,
    account: @Composable () -> Unit,
    tasks: (@Composable () -> Unit)? = null,
    offer: (@Composable () -> Unit)? = null,
) {
    val recent = model.homeRows(FileList.RECENT)
    val favourites = model.homeRows(FileList.FAVOURITES)
    LaunchedEffect(model) { model.refreshHome() }
    // Plain memory, not state: written while drawing.
    val drawn = remember { booleanArrayOf(false) }
    // On a tablet Home keeps a readable width, in the middle.
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        // The rows shown are read once per composition, and the list's
        // blocks never come and go (each holds its content or nothing): a
        // block appearing, or a row read again while the list measured
        // (a favourite marked elsewhere), disagreed with the measured
        // count and threw IndexOutOfBounds in the list's measure.
        val recentRows = (0 until minOf(recent.count, RECENT_ON_HOME)).mapNotNull { recent.row(it) }
        val favouriteRows = (0 until minOf(favourites.count, FAVOURITES_ON_HOME)).mapNotNull { favourites.row(it) }
        val recentKnown = recent.known
        LazyColumn(Modifier.widthIn(max = 840.dp).fillMaxSize().testTag("home"), contentPadding = PaddingValues(bottom = 88.dp)) {
            // Keys throughout: rows replacing the held place must not take
            // the place's slot (a frame showed a gap and a missing first row).
            item(key = "search") { TopSearchBar(onSearch) { account() } }
            // Tasks' way in on phones (the bar keeps its four places).
            item(key = "tasks") { if (tasks != null) tasks() }
            item(key = "files-app") { if (filesAppTip) FilesAppTip(onFilesApp, onDismissFilesApp) }
            item(key = "offer") { if (offer != null) offer() }
            item(key = "recent-head") {
                SectionTitle(stringResource(R.string.recent)) {
                    if (recentRows.isNotEmpty()) TextButton(onClick = onSeeAll, modifier = Modifier.testTag("see-all")) { Text(stringResource(R.string.see_all)) }
                }
            }
            items(recentRows.size, key = { "recent:" + recentRows[it].entry.path }) { i ->
                val r = recentRows[i]
                Box(
                    Modifier.drawWithContent {
                        drawContent()
                        // The cold start's mark: the first frame with Home's rows.
                        if (!drawn[0]) {
                            drawn[0] = true
                            Timings.mark("start-first-rows")
                            Timings.end(Timings.SIGN_IN)
                        }
                    },
                ) { EntryRow(model.core, r.entry, selected = false, onOpen = onOpen, fetch = model.fetchOf(r.entry)) }
            }
            item(key = "recent-place") {
                when {
                    recentRows.isNotEmpty() -> {}
                    recentKnown -> EmptyState(R.drawable.ic_clock, stringResource(R.string.nothing_here), modifier = Modifier.fillMaxWidth().heightIn(min = 240.dp))
                    // Not read yet and nothing cached: the list's place is
                    // held, no spinner.
                    else -> Spacer(Modifier.height(240.dp))
                }
            }
            item(key = "favourites-head") {
                if (favouriteRows.isNotEmpty()) {
                    SectionTitle(stringResource(R.string.favourites)) {
                        TextButton(onClick = onSeeFavourites, modifier = Modifier.testTag("see-favourites")) { Text(stringResource(R.string.see_all)) }
                    }
                }
            }
            items(favouriteRows.size, key = { "favourite:" + favouriteRows[it].entry.path }) { i ->
                val r = favouriteRows[i]
                EntryRow(model.core, r.entry, selected = false, onOpen = onOpen, fetch = model.fetchOf(r.entry))
            }
        }
    }
    // The cold start's end when the app opens on Home: the recent files
    // shown, or known to be none.
    ReportDrawnWhen { recent.count > 0 || recent.known }
}

/** Hearth in the system's Files app, as a one-time tip: a quiet row
 *  under the search bar with Open and a close button (Settings keeps a
 *  row for it). */
@Composable
private fun FilesAppTip(onOpen: () -> Unit, onDismiss: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(start = Gutter, end = 4.dp).heightIn(min = 56.dp).testTag("files-app-card"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_app_files), null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.primary)
        Spacer(Modifier.width(16.dp))
        Text(stringResource(R.string.in_files_app), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f).widthIn(min = 0.dp))
        TextButton(onClick = onOpen, modifier = Modifier.testTag("files-app-open")) { Text(stringResource(R.string.open)) }
        IconButton(onClick = onDismiss, modifier = Modifier.testTag("files-app-dismiss")) {
            Icon(painterResource(R.drawable.ic_close), stringResource(R.string.dismiss), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}
