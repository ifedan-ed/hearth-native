package com.danvics.hearth.files

import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.OnDevice
import com.danvics.hearth.ui.favouriteColour
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The size of a row's picture. */
private val THUMB = 40.dp

/** Thumbnails decoded, by path, etag and size: a list scrolled back
 *  draws from memory, the disk has the rest (the core's own cache). */
private val decoded = LruCache<String, ImageBitmap>(200)

/** A kept file's download, for its row's progress ring: the transfer's
 *  id and size, and the core's bytes done per transfer. */
class Fetch(val id: Long, val size: Long, val progress: kotlinx.coroutines.flow.StateFlow<Map<Long, Long>>)

/**
 * One file or folder in a list: its picture (the thumbnail when Hearth has
 * one, else the type's icon), name, a second line ([sub], or size and
 * date), marks (kept offline, downloading with [fetch]'s progress, on the
 * device, favourite) and its menu.
 */
@Composable
fun EntryRow(
    core: HearthInterface,
    e: FileEntry,
    selected: Boolean,
    onOpen: (FileEntry) -> Unit,
    sub: String? = null,
    fetch: Fetch? = null,
    menu: (@Composable () -> Unit)? = null,
) {
    val detail = sub ?: if (e.isDir) EntryText.date(e.mtimeMs) else "${EntryText.size(e.size)} · ${EntryText.date(e.mtimeMs)}"
    ListItem(
        modifier = Modifier.clickable { onOpen(e) }.testTag("row:${e.name}"),
        headlineContent = { Text(e.name, maxLines = 1, overflow = TextOverflow.MiddleEllipsis) },
        supportingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                when (e.onDevice) {
                    OnDevice.KEPT -> Mark(R.drawable.ic_on_device, R.string.kept_offline, MaterialTheme.colorScheme.primary, "kept:${e.name}")
                    OnDevice.OPENED -> Mark(R.drawable.ic_on_device, R.string.on_this_device, MaterialTheme.colorScheme.onSurfaceVariant, "opened:${e.name}")
                    OnDevice.FETCHING -> FetchMark(fetch, e.name)
                    OnDevice.NO -> Unit
                }
                if (e.favourite) Mark(R.drawable.ic_star, R.string.favourite, favouriteColour(), "fav:${e.name}")
                Text(detail, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        },
        leadingContent = { Picture(core, e) },
        trailingContent = menu,
        // Clear, not white: a row stands on whatever is behind it (the page,
        // Home's soft card); the open one takes the accent's soft fill.
        colors = ListItemDefaults.colors(
            containerColor = if (selected) MaterialTheme.colorScheme.secondaryContainer else androidx.compose.ui.graphics.Color.Transparent,
            supportingColor = MaterialTheme.colorScheme.onSurfaceVariant,
        ),
    )
}

@Composable
private fun Mark(icon: Int, label: Int, tint: androidx.compose.ui.graphics.Color, tag: String) {
    Icon(painterResource(icon), stringResource(label), Modifier.size(14.dp).testTag(tag), tint = tint)
    androidx.compose.foundation.layout.Spacer(Modifier.size(4.dp))
}

/**
 * A kept file on its way to the device: a small ring filling with its
 * download, empty while it waits (for a network, or for Wi-Fi). Only these
 * rows read the progress, so a download redraws its own row alone.
 */
@Composable
private fun FetchMark(fetch: Fetch?, name: String) {
    val done = fetch?.progress?.collectAsState()?.value?.get(fetch.id) ?: 0L
    val share = if (fetch != null && fetch.size > 0) (done.toFloat() / fetch.size).coerceIn(0f, 1f) else 0f
    androidx.compose.material3.CircularProgressIndicator(
        progress = { share },
        modifier = Modifier.size(14.dp).testTag("fetching:$name").semantics { contentDescription = "${(share * 100).toInt()}%" },
        strokeWidth = 2.dp,
        trackColor = MaterialTheme.colorScheme.outlineVariant,
    )
    androidx.compose.foundation.layout.Spacer(Modifier.size(4.dp))
}

/** The row's picture: a thumbnail, fetched off the main thread. */
@Composable
fun Picture(core: HearthInterface, e: FileEntry) {
    val px = with(LocalDensity.current) { THUMB.roundToPx() }
    val key = "${e.path}|${e.etag}|$px"
    // Keyed by the entry: a list without keys hands this slot another
    // entry when its rows move (a new sort, a reload), and a state kept
    // across that would show the last entry's picture.
    val thumb by androidx.compose.runtime.key(key) { produceState(decoded.get(key), key) {
        if (value != null || !e.hasPreview || e.id < 0) return@produceState
        val span = com.danvics.hearth.app.Timings.THUMB + " " + e.path
        com.danvics.hearth.app.Timings.start(span)
        value = withContext(Dispatchers.IO) {
            try {
                core.thumbnail(e.path, px.toUInt())?.let { f -> BitmapFactory.decodeFile(f)?.asImageBitmap() }
            } catch (x: CoreException) {
                null
            }
        }?.also {
            decoded.put(key, it)
            com.danvics.hearth.app.Timings.end(span)
        }
    } }
    Box(Modifier.size(THUMB), contentAlignment = Alignment.Center) {
        val t = thumb
        if (t != null) {
            Image(t, null, Modifier.size(THUMB).clip(RoundedCornerShape(8.dp)).testTag("thumb:${e.name}"), contentScale = ContentScale.Crop)
        } else {
            val dark = androidx.compose.foundation.isSystemInDarkTheme()
            val kind = FileKind.colour(e, dark)
            Icon(
                painterResource(FileKind.icon(e)), null, Modifier.size(if (e.isDir) 32.dp else 28.dp),
                tint = when {
                    e.isDir -> com.danvics.hearth.ui.hearthColours.folder
                    kind != null -> androidx.compose.ui.graphics.Color(kind)
                    else -> MaterialTheme.colorScheme.onSurfaceVariant
                },
            )
        }
    }
}

/** The row's menu button. */
@Composable
fun MenuButton(e: FileEntry, onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = Modifier.testTag("menu:${e.name}")) {
        Icon(painterResource(R.drawable.ic_more), stringResource(R.string.more), tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}
