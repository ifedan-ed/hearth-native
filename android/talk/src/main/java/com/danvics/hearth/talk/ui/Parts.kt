package com.danvics.hearth.talk.ui

import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.semantics
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.danvics.hearth.talk.model.Status
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext

/**
 * Pictures read from files on the device (a chat's photo, a message's
 * photo or sticker), decoded off the main thread at the size they are
 * drawn and kept in memory while the app runs: scrolling back shows them
 * at once.
 */
object Pictures {
    private val cache = object : LruCache<String, ImageBitmap>(48 * 1024 * 1024) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }

    fun cached(key: String): ImageBitmap? = cache.get(key)

    /** Files this phone could not draw (by the message's key): each is
     *  shown as a file from then on, wherever it stands. */
    val undrawn = mutableStateMapOf<String, Unit>()

    /** [path] decoded to at least [px] on its shorter side; a content URI
     *  (the device's photos) through the system's own thumbnails. */
    fun decode(context: android.content.Context, key: String, path: String, px: Int): ImageBitmap? {
        if (path.startsWith("content://")) {
            val bmp = context.contentResolver.loadThumbnail(android.net.Uri.parse(path), android.util.Size(px, px), null)
            return bmp.asImageBitmap().also { cache.put(key, it) }
        }
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        var sample = 1
        while (minOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= px) sample *= 2
        val bmp = BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample }) ?: return null
        return bmp.asImageBitmap().also { cache.put(key, it) }
    }
}

/** Waits until the app is in front: what a picture that could not be
 *  fetched is asked for again with. */
@Composable
fun rememberFront(): suspend () -> Unit {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    return remember(lifecycle) {
        suspend {
            lifecycle.currentStateFlow.first { it.isAtLeast(Lifecycle.State.STARTED) }
            Unit
        }
    }
}

/**
 * A picture fetched by [load] (a file path, or null when there is none),
 * keyed by [key]; [placeholder] shows until it is decoded or when there
 * is none. [onUndrawn] is told of a file this phone cannot draw (not of
 * one that could not be fetched).
 */
@Composable
fun FilePicture(
    key: String,
    size: Dp,
    modifier: Modifier,
    load: suspend () -> String?,
    contentScale: ContentScale = ContentScale.Crop,
    onUndrawn: () -> Unit = {},
    placeholder: @Composable () -> Unit = {},
) {
    val px = with(LocalDensity.current) { size.roundToPx() }
    val context = androidx.compose.ui.platform.LocalContext.current.applicationContext
    val cacheKey = "$key|$px"
    val picture by key(cacheKey) {
        produceState(Pictures.cached(cacheKey), cacheKey) {
            if (value != null) return@produceState
            val path = withContext(Dispatchers.IO) { runCatching { load() }.getOrNull() } ?: return@produceState
            value = withContext(Dispatchers.IO) { runCatching { Pictures.decode(context, cacheKey, path, px) }.getOrNull() }
            if (value == null) onUndrawn()
        }
    }
    val p = picture
    if (p != null) Image(p, null, modifier, contentScale = contentScale) else Box(modifier) { placeholder() }
}

/** Picks an initials avatar's tone for a name: its hash (a person keeps
 *  their colour); the sample chats give the mockups' own picks. */
val LocalTone = androidx.compose.runtime.staticCompositionLocalOf<(String) -> Int> { { it.hashCode() } }

/** Up to two initials of a name ("Sam Adeyemi" is SA). */
fun initials(name: String): String =
    name.split(' ', '.', '_', '@', '-').filter { it.isNotBlank() }.take(2).joinToString("") { it.take(1).uppercase() }.ifEmpty { "?" }

/**
 * A round photo of [size]: the picture [load] gives, or the name's
 * initials on one of the calm tones (picked from the name, so a person
 * keeps their colour).
 */
@Composable
fun Avatar(name: String, size: Dp, pictureKey: String?, load: suspend () -> String?, modifier: Modifier = Modifier) {
    val (fill, ink) = talkColours.tones[Math.floorMod(LocalTone.current(name), talkColours.tones.size)]
    val shape = Modifier.size(size).clip(CircleShape)
    val letters: @Composable () -> Unit = {
        Box(shape.background(fill), contentAlignment = Alignment.Center) {
            // The letters keep their share of the circle at every text
            // size (in sp they outgrew a small one at the largest).
            // A line exactly the letters' size, centred: the theme's line
            // height (in sp) grows with the text size and pushed them low.
            val letterSize = with(LocalDensity.current) { (size * 0.36f).toSp() }
            Text(
                initials(name), color = ink, fontSize = letterSize, fontWeight = FontWeight.SemiBold, maxLines = 1,
                style = androidx.compose.ui.text.TextStyle(
                    lineHeight = letterSize,
                    lineHeightStyle = androidx.compose.ui.text.style.LineHeightStyle(
                        androidx.compose.ui.text.style.LineHeightStyle.Alignment.Center,
                        androidx.compose.ui.text.style.LineHeightStyle.Trim.Both,
                    ),
                ),
            )
        }
    }
    Box(modifier) {
        if (pictureKey == null) letters() else FilePicture(pictureKey, size, shape, load, placeholder = letters)
    }
}

/** An unread count: the accent's fill, grey for a muted chat. */
@Composable
fun Badge(count: Int, muted: Boolean, modifier: Modifier = Modifier) {
    val c = talkColours
    Box(
        modifier.defaultMinSize(22.dp, 22.dp).background(if (muted) c.mutedBadge else c.accentFill, RoundedCornerShape(11.dp)).padding(horizontal = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            if (count > 999) "999+" else count.toString(),
            color = if (muted) Color.White else c.onAccentFill,
            style = MaterialTheme.typography.labelMedium.copy(fontSize = 12.5.sp, fontWeight = FontWeight.Medium),
        )
    }
}

/**
 * A message's ticks, drawn (Fluent has no double tick): one check when
 * sent, two when read. Nothing while sending (the clock icon says so) or
 * after a failure (the error icon).
 */
@Composable
fun Ticks(status: Status, colour: Color, modifier: Modifier = Modifier, height: Dp = with(LocalDensity.current) { 11.sp.toDp() }) {
    val double = status == Status.Read
    if (status != Status.Sent && !double) return
    val w = if (double) height * 16f / 11f else height * 11.5f / 11f
    Canvas(modifier.size(w, height)) {
        val s = size.height / 11f
        val stroke = Stroke(width = 1.45f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
        fun line(p: List<Offset>) = drawPath(Path().apply { moveTo(p[0].x * s, p[0].y * s); for (q in p.drop(1)) lineTo(q.x * s, q.y * s) }, colour, style = stroke)
        line(listOf(Offset(1f, 6.2f), Offset(4f, 9.2f), Offset(10.5f, 1.8f)))
        if (double) line(listOf(Offset(7.4f, 8.6f), Offset(8.1f, 9.2f), Offset(14.6f, 1.8f)))
    }
}

/**
 * A picture that may move (an animated sticker's WebP, a GIF of GIPHY's),
 * decoded by the platform's ImageDecoder: an animated one plays while it
 * is on the screen (started as it is drawn, stopped as it leaves), a still
 * one shows still; the moving kind says so ("Animated").
 */
@Composable
fun MovingPicture(key: String, modifier: Modifier, load: suspend () -> String?, fill: Boolean = false) {
    val drawable by produceState<android.graphics.drawable.Drawable?>(null, key) {
        value = withContext(Dispatchers.IO) {
            runCatching {
                load()?.let { path ->
                    android.graphics.ImageDecoder.decodeDrawable(android.graphics.ImageDecoder.createSource(java.io.File(path)))
                }
            }.getOrNull()
        }
    }
    val d = drawable
    if (d == null) {
        Box(modifier)
        return
    }
    val moving = d is android.graphics.drawable.AnimatedImageDrawable
    androidx.compose.ui.viewinterop.AndroidView(
        factory = { c -> android.widget.ImageView(c) },
        update = { v ->
            v.scaleType = if (fill) android.widget.ImageView.ScaleType.CENTER_CROP else android.widget.ImageView.ScaleType.FIT_CENTER
            if (v.drawable !== d) v.setImageDrawable(d)
            (d as? android.graphics.drawable.AnimatedImageDrawable)?.start()
        },
        onRelease = { (d as? android.graphics.drawable.AnimatedImageDrawable)?.stop() },
        modifier = modifier.semantics { if (moving) stateDescription = "Animated" },
    )
}
