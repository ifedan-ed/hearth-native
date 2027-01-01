@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class, androidx.compose.material3.ExperimentalMaterial3Api::class)

package com.danvics.hearth.copilot

import android.annotation.SuppressLint
import android.graphics.BitmapFactory
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.danvics.hearth.R
import com.danvics.hearth.core.CopilotCard
import com.danvics.hearth.core.CopilotCardKind
import com.danvics.hearth.core.CopilotField
import com.danvics.hearth.core.CopilotMade
import com.danvics.hearth.core.CopilotProposal
import com.danvics.hearth.core.CopilotSaved
import com.danvics.hearth.core.copilotMarkdown
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/** Hearth's link to a place in Files, which the app opens natively. */
fun filesLink(path: String): String = "/files/all" + path.split('/').joinToString("/") { android.net.Uri.encode(it) }

/**
 * One result of a turn (a figure or picture, a page, a file, a
 * presentation, report or infographic), as the web's views draw it: a
 * card of its own. [onLink] opens a Hearth link (Show in Files).
 *
 * Hearth's figures, slides and posters are SVG, which Android does not
 * draw: each is shown by the isolated web view as a picture only (no
 * scripts, no touches; the card's own buttons act).
 */
@Composable
fun ResultCard(card: CopilotCard, model: CopilotModel, onLink: (String) -> Unit) {
    Surface(Modifier.fillMaxWidth().testTag("copilot-card-${card.kind.name.lowercase()}"), shape = RoundedCornerShape(20.dp), color = hearthColours.fill) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            when (card.kind) {
                CopilotCardKind.PICTURE -> PictureBody(card, model, onLink)
                CopilotCardKind.PAGE -> PageBody(card, model, onLink)
                CopilotCardKind.FILE -> {
                    Head(card.title, listOf(card.detail, card.path).filter { it.isNotEmpty() }.joinToString(" · "))
                    if (card.path.isNotEmpty()) ShowInFiles { onLink(filesLink(card.path)) }
                }
                CopilotCardKind.MADE -> MadeBody(card, model, onLink)
            }
        }
    }
}

@Composable
private fun Head(title: String, line: String, failed: Boolean = false) {
    Text(title, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
    if (line.isNotEmpty()) {
        Text(
            line, style = MaterialTheme.typography.bodyMedium,
            color = if (failed) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.testTag("copilot-made-line"),
        )
    }
}

@Composable
private fun ShowInFiles(onClick: () -> Unit) {
    Button(onClick = onClick, modifier = Modifier.testTag("copilot-show-in-files")) { Text(stringResource(R.string.copilot_show_in_files)) }
}

/** Show in Files for what is in Files, else Save to Files (the Copilot
 *  may not use Files: what it made stays in the chat until saved). */
@Composable
private fun SaveOrShow(path: String, save: suspend () -> CopilotSaved?, onLink: (String) -> Unit) {
    var saved by remember { mutableStateOf<CopilotSaved?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val at = saved?.path ?: path
    if (at.isNotEmpty()) {
        ShowInFiles { onLink(filesLink(at)) }
    } else {
        Button(
            onClick = {
                busy = true
                scope.launch {
                    saved = save()
                    busy = false
                }
            },
            enabled = !busy, modifier = Modifier.testTag("copilot-save-to-files"),
        ) {
            Icon(painterResource(R.drawable.ic_save), null, Modifier.size(18.dp))
            Text(stringResource(R.string.copilot_save_to_files), Modifier.padding(start = 6.dp))
        }
    }
}

/** Writes to the place chosen in the save dialog; said when it could not. */
internal suspend fun saveTo(context: android.content.Context, uri: android.net.Uri, write: (java.io.OutputStream) -> Unit) {
    val saved = withContext(Dispatchers.IO) { runCatching { context.contentResolver.openOutputStream(uri)?.use(write) }.getOrNull() != null }
    if (!saved) android.widget.Toast.makeText(context, R.string.not_saved, android.widget.Toast.LENGTH_LONG).show()
}

/** Download: the file fetched, then the system's save dialog, the bytes
 *  written where the person chose. */
@Composable
private fun Download(mime: String, fetch: suspend () -> File?) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var file by remember { mutableStateOf<File?>(null) }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(mime)) { uri ->
        val f = file ?: return@rememberLauncherForActivityResult
        if (uri != null) {
            scope.launch { saveTo(context, uri) { o -> f.inputStream().use { it.copyTo(o) } } }
        }
    }
    OutlinedButton(
        onClick = {
            scope.launch {
                val f = fetch() ?: return@launch
                file = f
                save.launch(f.name)
            }
        },
        modifier = Modifier.testTag("copilot-download"),
    ) {
        Icon(painterResource(R.drawable.ic_download), null, Modifier.size(18.dp))
        Text(stringResource(R.string.copilot_download), Modifier.padding(start = 6.dp))
    }
}

/** Whether a file on the device is SVG (text; the others start with their
 *  own bytes). */
private fun isSvg(path: String): Boolean {
    val head = File(path).inputStream().use { i ->
        val b = ByteArray(256)
        String(b, 0, maxOf(0, i.read(b)))
    }
    return head.contains("<svg") || head.startsWith("<?xml")
}

/** A picture file on the device: SVG in the isolated web view (a picture
 *  only), anything else as an image. */
@Composable
internal fun PictureFile(path: String, modifier: Modifier, description: String) {
    val drawn by produceState<Any?>(null, path) {
        value = withContext(Dispatchers.IO) {
            if (isSvg(path)) svgPage(File(path).readText()) else BitmapFactory.decodeFile(path)?.asImageBitmap()
        }
    }
    Box(modifier.semantics { contentDescription = description }) {
        when (val d = drawn) {
            // A web view of its own per picture: it never loads anew.
            is String -> key(d) { IsolatedPage(d, Modifier.fillMaxSize(), picture = true) }
            is ImageBitmap -> Image(d, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
            else -> Unit
        }
    }
}

/** A page holding an SVG as a picture (an <img>: none of its scripts
 *  run), as wide as the frame, its height by its own shape (the frame
 *  has that shape; a height of 100vh drew nothing, the web view's
 *  height being unknown as it loads). */
internal fun svgPage(svg: String): String {
    val b64 = android.util.Base64.encodeToString(svg.toByteArray(), android.util.Base64.NO_WRAP)
    return "<!doctype html><html><head><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">" +
        "<style>html,body{margin:0;padding:0;background:transparent;overflow:hidden}" +
        "img{display:block;width:100%;height:auto}</style></head>" +
        "<body><img alt=\"\" src=\"data:image/svg+xml;base64,$b64\"></body></html>"
}

/** A figure (its light or dark version for the theme) or a picture made;
 *  a tap shows it larger; Save to Files and Download. */
@Composable
private fun PictureBody(card: CopilotCard, model: CopilotModel, onLink: (String) -> Unit) {
    val dark = isSystemInDarkTheme() && card.figure
    val path by produceState<String?>(null, card.key, dark) { value = model.picture(card.key, dark) }
    var big by remember { mutableStateOf(false) }
    val ratio = if (card.width > 0u && card.height > 0u) card.width.toFloat() / card.height.toFloat() else 4f / 3f
    Box(Modifier.fillMaxWidth().aspectRatio(ratio).clip(RoundedCornerShape(12.dp)).clickable { big = true }.testTag("copilot-picture")) {
        path?.let { PictureFile(it, Modifier.fillMaxSize(), card.title) }
    }
    if (!card.figure) Text(card.title, style = MaterialTheme.typography.bodyMedium)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        SaveOrShow(card.path, { model.savePicture(card.key) }, onLink)
        Download("image/*") { model.pictureFile(card.key, card.title) }
    }
    val p = path
    if (big && p != null) {
        Dialog(onDismissRequest = { big = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                Column(Modifier.statusBarsPadding()) {
                    HearthTopBar(card.title, onBack = { big = false })
                    PictureFile(p, Modifier.fillMaxSize().padding(16.dp).testTag("copilot-picture-full"), card.title)
                }
            }
        }
    }
}

/** A page made: working in an isolated web view, Open, Download, and
 *  Save to Files or Show in Files. */
@Composable
private fun PageBody(card: CopilotCard, model: CopilotModel, onLink: (String) -> Unit) {
    Head(card.title, "")
    val html by produceState<String?>(null, card.key) { value = model.page(card.key) }
    var open by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    // Download: the system's save dialog, the page's HTML written there.
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/html")) { uri ->
        val page = html ?: return@rememberLauncherForActivityResult
        if (uri != null) scope.launch { saveTo(context, uri) { it.write(page.toByteArray()) } }
    }
    html?.let { IsolatedPage(it, Modifier.fillMaxWidth().height(320.dp).clip(RoundedCornerShape(12.dp))) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = { open = true }, enabled = html != null, modifier = Modifier.testTag("copilot-page-open")) {
            Icon(painterResource(R.drawable.ic_open), null, Modifier.size(18.dp))
            Text(stringResource(R.string.open), Modifier.padding(start = 6.dp))
        }
        OutlinedButton(onClick = { save.launch("${card.title}.html") }, enabled = html != null) {
            Icon(painterResource(R.drawable.ic_download), null, Modifier.size(18.dp))
            Text(stringResource(R.string.copilot_download), Modifier.padding(start = 6.dp))
        }
        SaveOrShow(card.path, { model.savePage(card.key) }, onLink)
    }
    val page = html
    if (open && page != null) {
        Dialog(onDismissRequest = { open = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                Column(Modifier.statusBarsPadding()) {
                    HearthTopBar(card.title, onBack = { open = false })
                    IsolatedPage(page, Modifier.fillMaxSize().testTag("copilot-page-full"))
                }
            }
        }
    }
}

/** A presentation, report or infographic: its line of state while it is
 *  built (read again every few seconds), then its slides (a viewer), its
 *  sections or its poster, with Save to Files or Show in Files, Download
 *  and a presentation's theme. */
@Composable
private fun MadeBody(card: CopilotCard, model: CopilotModel, onLink: (String) -> Unit) {
    var made by remember { mutableStateOf<CopilotMade?>(null) }
    var poster by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(card.key) {
        while (true) {
            made = model.made(card.made, card.key) ?: made
            if (made?.status != "building") break
            delay(3000)
        }
        if (card.made == "infographic" && made?.status == "done") poster = model.poster(card.key)
    }
    val m = made
    Head(m?.title?.ifEmpty { null } ?: card.title, m?.line ?: stringResource(R.string.copilot_planning), m?.status == "failed")
    if (m == null) return
    when (card.made) {
        "presentation" -> if (m.parts.isNotEmpty()) Slides(card, model, m)
        "report" -> Column(Modifier.testTag("copilot-sections"), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            m.parts.forEachIndexed { i, p ->
                Column {
                    Text("${i + 1}. ${p.title}", style = MaterialTheme.typography.titleSmall)
                    if (p.detail.isNotEmpty()) {
                        Text(
                            p.detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 2, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
        else -> poster?.let {
            val ratio = if (m.width > 0 && m.height > 0) (m.width / m.height).toFloat() else 0.7f
            PictureFile(it, Modifier.fillMaxWidth().aspectRatio(ratio).clip(RoundedCornerShape(12.dp)), m.title)
        }
    }
    if (m.status == "done" && m.mine) MadeActions(card, model, m, onLink) { made = it }
}

@Composable
private fun MadeActions(card: CopilotCard, model: CopilotModel, m: CopilotMade, onLink: (String) -> Unit, onMade: (CopilotMade) -> Unit) {
    var savedPath by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var themes by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val mime = when (card.made) {
        "presentation" -> "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        "report" -> "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        else -> "image/*"
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        val p = savedPath
        when {
            p != null -> ShowInFiles { onLink(filesLink(p)) }
            // Saved before, where Hearth saves it: the top of Files.
            m.saved != 0L -> ShowInFiles { onLink("/files/id/${m.saved}") }
            else -> Button(
                onClick = {
                    busy = true
                    scope.launch {
                        savedPath = model.saveMade(card.made, card.key)?.path
                        busy = false
                    }
                },
                enabled = !busy, modifier = Modifier.testTag("copilot-save-to-files"),
            ) {
                Icon(painterResource(R.drawable.ic_save), null, Modifier.size(18.dp))
                Text(stringResource(R.string.copilot_save_to_files), Modifier.padding(start = 6.dp))
            }
        }
        Download(mime) { model.madeFile(card.made, card.key, m.title) }
        if (card.made == "presentation" && m.themes.size > 1) {
            Box {
                OutlinedButton(onClick = { themes = true }, enabled = !busy, modifier = Modifier.testTag("copilot-theme")) {
                    Text(stringResource(R.string.copilot_theme))
                }
                DropdownMenu(themes, onDismissRequest = { themes = false }) {
                    m.themes.forEach { t ->
                        DropdownMenuItem(
                            text = { Text(t.name) },
                            trailingIcon = if (t.id == m.theme) ({ Icon(painterResource(R.drawable.ic_check), null) }) else null,
                            onClick = {
                                themes = false
                                busy = true
                                scope.launch {
                                    model.retheme(card.key, t.id)?.let(onMade)
                                    savedPath = null
                                    busy = false
                                }
                            },
                        )
                    }
                }
            }
        }
    }
}

/** A presentation's slides: the one shown, its title and "n / m", the
 *  arrows; a tap opens it full screen. */
@Composable
private fun Slides(card: CopilotCard, model: CopilotModel, m: CopilotMade) {
    var at by remember { mutableIntStateOf(0) }
    var full by remember { mutableStateOf(false) }
    val n = at.coerceIn(0, m.parts.size - 1)
    val slide = m.parts[n]
    val path by produceState<String?>(null, n, slide.version) {
        value = if (slide.ready) model.slide(card.key, n + 1, slide.version) else null
    }
    Box(
        Modifier.fillMaxWidth().aspectRatio(16f / 9f).clip(RoundedCornerShape(10.dp)).background(MaterialTheme.colorScheme.background)
            .clickable { full = true }.testTag("copilot-slide"),
        contentAlignment = Alignment.Center,
    ) {
        val p = path
        if (p != null) {
            PictureFile(p, Modifier.fillMaxSize(), stringResource(R.string.copilot_slide, n + 1, slide.title))
        } else {
            Text(slide.title, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(slide.title, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        SlideArrows(n, m.parts.size) { at = it }
    }
    if (full) {
        Dialog(onDismissRequest = { full = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                Column(Modifier.statusBarsPadding()) {
                    HearthTopBar(slide.title, onBack = { full = false }) { SlideArrows(n, m.parts.size) { at = it } }
                    Box(Modifier.fillMaxSize().padding(16.dp), contentAlignment = Alignment.Center) {
                        path?.let { PictureFile(it, Modifier.fillMaxWidth().aspectRatio(16f / 9f).testTag("copilot-slides"), slide.title) }
                    }
                }
            }
        }
    }
}

/** "‹ n / m ›" between slides. */
@Composable
private fun SlideArrows(at: Int, count: Int, go: (Int) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = { go(at - 1) }, enabled = at > 0, modifier = Modifier.testTag("copilot-slide-previous")) {
            Icon(painterResource(R.drawable.ic_chevron_left), stringResource(R.string.copilot_slide_previous))
        }
        Text(stringResource(R.string.copilot_position, at + 1, count), style = MaterialTheme.typography.labelMedium)
        IconButton(onClick = { go(at + 1) }, enabled = at < count - 1, modifier = Modifier.testTag("copilot-slide-next")) {
            Icon(painterResource(R.drawable.ic_chevron_right), stringResource(R.string.copilot_slide_next))
        }
    }
}

/**
 * A page the Copilot made, from its HTML string, in a web view of its own
 * with scripts on and nothing else: no network (every load refused), no
 * files, no session (its origin is nobody's, so no cookie of Hearth's is
 * sent or readable), no navigation away, no windows. A [picture] (an SVG
 * shown): scripts off, see-through, and no touches unless it [zooms] (a
 * picture viewer's: pinch and double-tap zoom, drag to move).
 */
@SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
@Composable
fun IsolatedPage(html: String, modifier: Modifier, picture: Boolean = false, zooms: Boolean = false) {
    AndroidView(
        modifier = modifier,
        factory = { context ->
            WebView(context).apply {
                settings.javaScriptEnabled = !picture
                settings.blockNetworkLoads = true
                settings.allowFileAccess = false
                settings.allowContentAccess = false
                settings.domStorageEnabled = false
                settings.javaScriptCanOpenWindowsAutomatically = false
                settings.setSupportMultipleWindows(false)
                settings.setGeolocationEnabled(false)
                android.webkit.CookieManager.getInstance().setAcceptThirdPartyCookies(this, false)
                if (picture) {
                    setBackgroundColor(android.graphics.Color.TRANSPARENT)
                    isVerticalScrollBarEnabled = false
                    isHorizontalScrollBarEnabled = false
                }
                if (picture && zooms) {
                    // Pinch zooms by the web view's own zoom (the page's
                    // viewport allows 1 to 8 times). A double tap, which a
                    // mobile page's viewport turns off in the web view,
                    // zooms in three times here, keeping the tapped point
                    // under the finger (zoomBy zooms about the view's
                    // middle), and out again to the whole picture (zoomBy
                    // is clamped to the viewport's smallest scale; 0.01
                    // is refused).
                    settings.setSupportZoom(true)
                    settings.builtInZoomControls = true
                    settings.displayZoomControls = false
                    val view = this
                    val taps = android.view.GestureDetector(
                        context,
                        object : android.view.GestureDetector.SimpleOnGestureListener() {
                            override fun onDoubleTap(e: android.view.MotionEvent): Boolean {
                                @Suppress("DEPRECATION")
                                val before = view.scale
                                if (before > view.resources.displayMetrics.density * 1.05f) {
                                    view.zoomBy(0.02f)
                                    return true
                                }
                                // The tapped point in the page's own units.
                                val x = (view.scrollX + e.x) / before
                                val y = (view.scrollY + e.y) / before
                                view.zoomBy(3f)
                                // The zoom lands in a frame or two; then the
                                // point goes back under the finger.
                                view.postDelayed({
                                    @Suppress("DEPRECATION")
                                    val after = view.scale
                                    view.scrollTo((x * after - e.x).toInt().coerceAtLeast(0), (y * after - e.y).toInt().coerceAtLeast(0))
                                }, 300)
                                return true
                            }
                        },
                    )
                    setOnTouchListener { _, e ->
                        taps.onTouchEvent(e)
                        false
                    }
                } else if (picture) {
                    // The card's own taps act: the picture takes none.
                    setOnTouchListener { _, _ -> false }
                    isClickable = false
                    isFocusable = false
                }
                webViewClient = object : WebViewClient() {
                    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

                    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                        val scheme = request.url.scheme.orEmpty()
                        return if (scheme == "data" || scheme == "blob" || scheme == "about") null else REFUSED()
                    }
                }
                loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
            }
        },
    )
}

/** The answer to any load a page tries: nothing. */
@Suppress("FunctionName")
private fun REFUSED() = WebResourceResponse("text/plain", "utf-8", 403, "Refused", emptyMap(), java.io.ByteArrayInputStream(ByteArray(0)))

/** A proposal (send this mail, add this event): what will be done and each
 *  field as it will be used (a document's text formatted, a file's
 *  changes as a diff, a drawing as the picture), Confirm and Decline while
 *  it waits; its state after, with Open when it made something. */
@Composable
fun ProposalCard(p: CopilotProposal, enabled: Boolean, onLink: (String) -> Unit, onDecide: (Boolean) -> Unit) {
    Surface(Modifier.fillMaxWidth().testTag("copilot-proposal"), shape = RoundedCornerShape(20.dp), color = hearthColours.fill) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(p.summary, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                val state = when (p.state) {
                    "done" -> R.string.copilot_done
                    "declined" -> R.string.copilot_declined
                    "failed" -> R.string.copilot_failed_word
                    else -> null
                }
                state?.let { Text(stringResource(it), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            }
            p.fields.forEach { f -> Field(p, f, onLink) }
            if (p.state == "pending") {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { onDecide(true) }, enabled = enabled, modifier = Modifier.testTag("copilot-confirm")) {
                        Text(stringResource(R.string.copilot_confirm))
                    }
                    OutlinedButton(onClick = { onDecide(false) }, enabled = enabled, modifier = Modifier.testTag("copilot-decline")) {
                        Text(stringResource(R.string.copilot_decline))
                    }
                }
            } else if (p.state == "failed" && p.result.isNotEmpty()) {
                Text(p.result, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
            }
            if (p.state == "done" && p.link.isNotEmpty()) {
                OutlinedButton(onClick = { onLink(p.link) }, modifier = Modifier.testTag("copilot-proposal-open")) {
                    Icon(painterResource(R.drawable.ic_open), null, Modifier.size(18.dp))
                    Text(stringResource(R.string.open), Modifier.padding(start = 6.dp))
                }
            }
        }
    }
}

@Composable
private fun Field(p: CopilotProposal, f: CopilotField, onLink: (String) -> Unit) {
    Column {
        Text(f.label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        when {
            f.markdown -> MdBlocks(remember(f.value) { copilotMarkdown(f.value) }, MdActions(onCite = {}, onLink = onLink))
            f.label == "Changes" && p.tool in listOf("edit_file", "edit_space_page") -> Diff(f.value)
            f.picture -> Drawing(f.value, f.label)
            else -> Text(f.value, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/** A drawing on a proposal (an SVG Hearth cleaned: write_svg's, or one
 *  create_file writes): the picture in the isolated web view, never its
 *  text; a tap shows it larger. */
@Composable
private fun Drawing(svg: String, label: String) {
    val page = remember(svg) { svgPage(svg) }
    var big by remember { mutableStateOf(false) }
    Box(
        Modifier.fillMaxWidth().aspectRatio(4f / 3f).clip(RoundedCornerShape(12.dp)).clickable { big = true }
            .semantics { contentDescription = label }.testTag("copilot-drawing"),
    ) {
        IsolatedPage(page, Modifier.fillMaxSize(), picture = true)
    }
    if (big) {
        Dialog(onDismissRequest = { big = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                Column(Modifier.statusBarsPadding()) {
                    HearthTopBar(label, onBack = { big = false })
                    IsolatedPage(page, Modifier.fillMaxSize().padding(16.dp).testTag("copilot-drawing-full"), picture = true)
                }
            }
        }
    }
}

/** A unified diff, a row a line: added and removed lines marked. */
@Composable
private fun Diff(text: String) {
    val added = Color(0x2E2E9E44)
    val removed = MaterialTheme.colorScheme.error.copy(alpha = 0.18f)
    val hunk = MaterialTheme.colorScheme.outline.copy(alpha = 0.15f)
    Column(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).testTag("copilot-diff")) {
        text.trimEnd('\n').split('\n').forEach { l ->
            val tint = when {
                l.startsWith("@@") -> hunk
                l.startsWith("+") -> added
                l.startsWith("-") -> removed
                else -> Color.Transparent
            }
            Text(
                l.ifEmpty { " " }, Modifier.background(tint).padding(horizontal = 6.dp), fontFamily = FontFamily.Monospace,
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

/** A page holding an SVG as a picture to look at closely (an <img>: none
 *  of its scripts run): as wide as the screen, its height by its own
 *  shape (a height from the screen's, 100% or 100vh, drew nothing: the
 *  web view's height is not known as it loads), zoomed by pinch or double
 *  tap up to eight times. */
internal fun svgZoomPage(svg: String): String {
    val b64 = android.util.Base64.encodeToString(svg.toByteArray(), android.util.Base64.NO_WRAP)
    return "<!doctype html><html><head><meta name=\"viewport\" content=\"width=device-width,initial-scale=1," +
        "minimum-scale=1,maximum-scale=8,user-scalable=yes\">" +
        "<style>html,body{margin:0;padding:0;background:transparent}" +
        "img{display:block;width:100%;height:auto}</style></head>" +
        "<body><img alt=\"\" src=\"data:image/svg+xml;base64,$b64\"></body></html>"
}
