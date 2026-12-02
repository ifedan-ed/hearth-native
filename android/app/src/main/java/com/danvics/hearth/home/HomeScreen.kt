package com.danvics.hearth.home

import androidx.activity.compose.ReportDrawnWhen
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.ui.draw.drawWithContent
import com.danvics.hearth.app.Timings
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.FileList
import com.danvics.hearth.files.EntryRow
import com.danvics.hearth.files.FilesModel
import com.danvics.hearth.files.NewActions
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.LargeTitle
import com.danvics.hearth.ui.RoundAction
import com.danvics.hearth.ui.SectionTitle
import com.danvics.hearth.ui.SoftCard

/** How many recent files Home's card lists before "See all". */
private const val RECENT_ON_HOME = 8

/** How many favourites Home's card lists before "See all". */
private const val FAVOURITES_ON_HOME = 5

/**
 * Home, where the app opens (docs/design.md, "Home"): the round quick
 * actions (Upload photos, Upload files, Scan, New folder; into
 * one's top folder), the one-time card that points to Hearth in the
 * system's Files app, the recent files in a soft card, and the
 * favourites in another (when there are any), both in Hearth's order. Everything is
 * drawn from the device's cache first; Hearth's answer follows.
 *
 * [offer] is a one-time card after sign-in (Hearth's contacts and
 * calendars on the device), shown under the Files app's.
 *
 * [onOpen] opens a recent item (a folder in Files, a file in its viewer);
 * [onSeeAll] shows Files' Recent, [onSeeFavourites] its Favourites. [headActions] are the head's buttons
 * (transfers, account).
 */
@Composable
fun HomeScreen(
    model: FilesModel,
    actions: NewActions,
    filesAppCard: Boolean,
    onFilesApp: () -> Unit,
    onDismissFilesApp: () -> Unit,
    onOpen: (FileEntry) -> Unit,
    onSeeAll: () -> Unit,
    onSeeFavourites: () -> Unit,
    headActions: @Composable () -> Unit,
    offer: (@Composable () -> Unit)? = null,
) {
    val recent = model.homeRows(FileList.RECENT)
    val favourites = model.homeRows(FileList.FAVOURITES)
    LaunchedEffect(model) { model.refreshHome() }
    // Plain memory, not state: written while drawing.
    val drawn = remember { booleanArrayOf(false) }
    // On a tablet Home keeps a readable width, in the middle.
    androidx.compose.foundation.layout.Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
    LazyColumn(Modifier.widthIn(max = 840.dp).fillMaxSize().testTag("home")) {
        item { LargeTitle(stringResource(R.string.home)) { headActions() } }
        item { QuickActions(actions) }
        if (filesAppCard) item { FilesAppCard(onFilesApp, onDismissFilesApp) }
        if (offer != null) item { offer() }
        item {
            SoftCard(
                Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp).testTag("recent-card").drawWithContent {
                    drawContent()
                    // The cold start's mark: the first frame with Home's rows.
                    if (!drawn[0] && recent.count > 0) {
                        drawn[0] = true
                        Timings.mark("start-first-rows")
                        Timings.end(Timings.SIGN_IN)
                    }
                },
            ) {
                Column(Modifier.padding(bottom = 8.dp)) {
                    SectionTitle(stringResource(R.string.recent)) {
                        if (recent.count > 0) TextButton(onClick = onSeeAll, modifier = Modifier.testTag("see-all")) { Text(stringResource(R.string.see_all)) }
                    }
                    when {
                        recent.count > 0 -> for (i in 0 until minOf(recent.count, RECENT_ON_HOME)) {
                            val r = recent.row(i) ?: continue
                            EntryRow(model.core, r.entry, selected = false, onOpen = onOpen, fetch = model.fetchOf(r.entry))
                        }
                        recent.known -> EmptyState(R.drawable.ic_clock, stringResource(R.string.nothing_here), modifier = Modifier.fillMaxWidth().heightIn(min = 240.dp))
                        // Not read yet and nothing cached: the card's own
                        // height holds the place, no spinner.
                        else -> Spacer(Modifier.height(240.dp))
                    }
                }
            }
        }
        if (favourites.count > 0) item {
            SoftCard(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp).testTag("favourites-card")) {
                Column(Modifier.padding(bottom = 8.dp)) {
                    SectionTitle(stringResource(R.string.favourites)) {
                        TextButton(onClick = onSeeFavourites, modifier = Modifier.testTag("see-favourites")) { Text(stringResource(R.string.see_all)) }
                    }
                    for (i in 0 until minOf(favourites.count, FAVOURITES_ON_HOME)) {
                        val r = favourites.row(i) ?: continue
                        EntryRow(model.core, r.entry, selected = false, onOpen = onOpen, fetch = model.fetchOf(r.entry))
                    }
                }
            }
        }
        item { Spacer(Modifier.height(16.dp)) }
    }
    }
    // The cold start's end when the app opens on Home: the recent files
    // shown, or known to be none.
    ReportDrawnWhen { recent.count > 0 || recent.known }
}

/** The four round actions, spread across the width. */
@Composable
private fun QuickActions(actions: NewActions) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.SpaceEvenly,
    ) {
        val m = Modifier.weight(1f)
        RoundAction(R.drawable.ic_image_add, stringResource(R.string.upload_photos), "quick-media", m, actions.media)
        RoundAction(R.drawable.ic_upload, stringResource(R.string.upload_files), "quick-files", m, actions.files)
        RoundAction(R.drawable.ic_scan, stringResource(R.string.scan), "quick-scan", m, actions.scan)
        RoundAction(R.drawable.ic_folder_plus, stringResource(R.string.new_folder), "quick-folder", m, actions.folder)
    }
}

/** Hearth in the system's Files app: open it there, or dismiss the card
 *  for good. Shown until dismissed (Settings keeps a row for it). */
@Composable
private fun FilesAppCard(onOpen: () -> Unit, onDismiss: () -> Unit) {
    SoftCard(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp).testTag("files-app-card")) {
        Row(Modifier.padding(start = Gutter, end = 4.dp).heightIn(min = 64.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_app_files), null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.primary)
            Spacer(Modifier.width(16.dp))
            Text(stringResource(R.string.in_files_app), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f).widthIn(min = 0.dp))
            TextButton(onClick = onOpen, modifier = Modifier.testTag("files-app-open")) { Text(stringResource(R.string.open)) }
            IconButton(onClick = onDismiss, modifier = Modifier.testTag("files-app-dismiss")) {
                Icon(painterResource(R.drawable.ic_close), stringResource(R.string.dismiss), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}
