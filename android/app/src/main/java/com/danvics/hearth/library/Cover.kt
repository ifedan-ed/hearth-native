package com.danvics.hearth.library

import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.BookKind
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.LibraryBook
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Covers decoded this session, by path and size: a shelf drawn again
 *  (a tab switched back to, a search typed) shows them in its first frame. */
private val covers = LruCache<String, ImageBitmap>(64)

/**
 * A file's cover at [width] (2:3, a book's shape): Hearth's preview (an
 * EPUB's own cover, a PDF's first page), kept on the device by the core's
 * thumbnail cache, so it shows offline too; until it comes, or without
 * one, the title on a tinted card.
 */
@Composable
fun Cover(core: HearthInterface, b: LibraryBook, width: Dp, modifier: Modifier = Modifier) {
    val height = width * 3 / 2
    val px = with(LocalDensity.current) { height.roundToPx() }
    val k = "${b.path}|$px"
    val image by key(k) {
        produceState(covers.get(k), k) {
            if (value != null) return@produceState
            value = withContext(Dispatchers.IO) {
                try {
                    core.thumbnail(b.path, px.toUInt())?.let { BitmapFactory.decodeFile(it)?.asImageBitmap() }
                } catch (e: CoreException) {
                    null
                }
            }?.also { covers.put(k, it) }
        }
    }
    val shape = RoundedCornerShape(if (width >= 80.dp) 8.dp else 4.dp)
    Box(modifier.size(width, height).clip(shape), contentAlignment = Alignment.Center) {
        val i = image
        if (i != null) {
            Image(i, null, Modifier.size(width, height).testTag("cover:${b.title}"), contentScale = ContentScale.Crop)
        } else {
            Box(Modifier.size(width, height).background(MaterialTheme.colorScheme.secondaryContainer), contentAlignment = Alignment.Center) {
                if (width >= 80.dp) {
                    Text(
                        b.title, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSecondaryContainer,
                        textAlign = TextAlign.Center, maxLines = 4, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(8.dp),
                    )
                } else {
                    Icon(
                        painterResource(if (b.kind == BookKind.PDF) R.drawable.ic_file_pdf else R.drawable.ic_app_library), null,
                        Modifier.size(width / 2), tint = MaterialTheme.colorScheme.onSecondaryContainer,
                    )
                }
            }
        }
    }
}
