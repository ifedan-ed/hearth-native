package com.danvics.hearth.pdf

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Paint
import android.graphics.Typeface
import android.os.SystemClock
import android.util.Log
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import android.content.Context
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.coreCall
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.PdfSignatureField
import com.danvics.hearth.core.SignCertificates
import com.danvics.hearth.core.SignPlace
import com.danvics.hearth.core.SignWith
import com.danvics.hearth.core.SignatureRole
import com.danvics.hearth.core.SignatureSource
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.tagsAsIds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import kotlin.math.max
import kotlin.math.min

/**
 * Signing a PDF oneself, as the web's Sign a PDF (SignYourself.tsx): the
 * signature (one saved on Hearth, the default first, or one drawn or
 * typed now and saved there too), its place on a page (a press puts it
 * there; 170 by 56 points, about 6 by 2 cm, as the web; on or near one
 * of the form's signature fields, into that field), the certificate
 * (the person's own, Hearth's, or the picture alone), and Sign. Hearth
 * makes the signature and keeps its record (docs/signing-legal.md); the
 * screen then shows the signed file.
 */
class SignState {
    /** The chosen saved signature, once there is one. */
    var signature by mutableStateOf<Long?>(null)
    /** Where it goes: a box on a page, or the form's own signature field
     *  (its `field`, the box then the field's). */
    var place by mutableStateOf<SignPlace?>(null)
    var certificates by mutableStateOf<SignCertificates?>(null)
    var with by mutableStateOf(SignWith.PICTURE)
    var busy by mutableStateOf(false)
    /** "Show name and date on the signature": the name and date beside the
     *  picture in a certificate signature's box, or the picture alone (the
     *  certificate and time stay in the signature). The person's last
     *  choice, kept on the device; on at first ([load]). */
    var nameDate by mutableStateOf(true)
        private set

    /** Reads the remembered "Show name and date". */
    fun load(context: Context) {
        nameDate = prefs(context).getBoolean(NAME_DATE, true)
    }

    /** Sets "Show name and date" and remembers it for the next signing. */
    fun setNameDate(context: Context, on: Boolean) {
        nameDate = on
        prefs(context).edit().putBoolean(NAME_DATE, on).apply()
    }

    private fun prefs(context: Context) = context.getSharedPreferences("signing", Context.MODE_PRIVATE)

    /** Puts the signature's box with its middle at ([x], [y]) on [page]
     *  of size [pageW] by [pageH] points, inside the page. */
    fun placeAt(page: Int, x: Double, y: Double, pageW: Double, pageH: Double) {
        val w = min(WIDTH, pageW)
        val h = min(HEIGHT, pageH)
        place = SignPlace(page.toUInt(), (x - w / 2).coerceIn(0.0, pageW - w), (y - h / 2).coerceIn(0.0, pageH - h), w, h, null)
    }

    /** Puts the signature into the form's signature field [f]: its box. */
    fun placeIn(f: PdfSignatureField) {
        place = SignPlace(f.page, f.rect.x0, f.rect.y0, f.rect.x1 - f.rect.x0, f.rect.y1 - f.rect.y0, f.name)
    }

    companion object {
        const val WIDTH = 170.0
        const val HEIGHT = 56.0
        private const val NAME_DATE = "nameDate"
    }
}

/** The sheet that picks or makes the signature. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SignatureSheet(core: HearthInterface, onChosen: (Long) -> Unit, onDismiss: () -> Unit) {
    val scope = rememberCoroutineScope()
    val saved = remember { mutableStateListOf<Pair<Long, ImageBitmap>>() }
    // The pad is there at once: drawing never waits for the saved
    // signatures, which come in above it when the server answers.
    var making by remember { mutableStateOf(SignatureSource.DRAWN) }
    var problem by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        val asked = SystemClock.elapsedRealtimeNanos()
        try {
            val marks = coreCall { core.savedSignatures() }.filter { it.role == SignatureRole.SIGNATURE }.sortedByDescending { it.isDefault }
            for (m in marks) {
                val path = coreCall { core.signaturePicture(m.id) }
                val b = withContext(Dispatchers.IO) { BitmapFactory.decodeFile(path) } ?: continue
                saved += m.id to b.asImageBitmap()
            }
        } catch (e: CoreException) {
            problem = e.words()
        }
        Log.i("hearth.timing", "pdf-signatures-load ${"%.1f".format((SystemClock.elapsedRealtimeNanos() - asked) / 1e6)}")
    }
    val keep: (ByteArray, SignatureSource) -> Unit = { png, source ->
        scope.launch {
            try {
                onChosen(coreCall { core.addSignature(SignatureRole.SIGNATURE, source, png) })
            } catch (e: CoreException) {
                problem = e.words()
            }
        }
    }
    ModalBottomSheet(onDismissRequest = onDismiss, modifier = Modifier.testTag("pdf-sign-sheet")) {
        Column(Modifier.tagsAsIds().padding(horizontal = Gutter).padding(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.pdf_signature), style = MaterialTheme.typography.titleMedium)
            if (saved.isNotEmpty()) {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(saved, key = { it.first }) { (id, picture) ->
                        Box(
                            Modifier
                                .size(160.dp, 64.dp)
                                .background(Color.White, RoundedCornerShape(12.dp))
                                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(12.dp))
                                .clickable { onChosen(id) }
                                .testTag("pdf-signature-$id")
                                .padding(6.dp),
                        ) { Image(picture, null, Modifier.fillMaxWidth()) }
                    }
                }
            }
            SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                val kinds = listOf(SignatureSource.DRAWN to R.string.pdf_draw, SignatureSource.TYPED to R.string.pdf_type)
                kinds.forEachIndexed { i, (k, label) ->
                    SegmentedButton(
                        selected = making == k,
                        onClick = { making = k },
                        shape = SegmentedButtonDefaults.itemShape(i, kinds.size),
                        modifier = Modifier.testTag("pdf-sign-${k.name.lowercase()}"),
                    ) { Text(stringResource(label)) }
                }
            }
            when (making) {
                SignatureSource.DRAWN -> DrawPad { keep(it, SignatureSource.DRAWN) }
                else -> TypePad { keep(it, SignatureSource.TYPED) }
            }
            problem?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        }
    }
}

/** A pad to draw a signature on, then Use. */
@Composable
private fun DrawPad(onDone: (ByteArray) -> Unit) {
    val strokes = remember { mutableStateListOf<List<Offset>>() }
    var current by remember { mutableStateOf<List<Offset>>(emptyList()) }
    var size by remember { mutableStateOf(androidx.compose.ui.geometry.Size.Zero) }
    Canvas(
        Modifier
            .fillMaxWidth()
            .height(160.dp)
            .background(Color.White, RoundedCornerShape(12.dp))
            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(12.dp))
            .testTag("pdf-sign-pad")
            .pointerInput(Unit) {
                detectDragGestures(
                    onDragStart = { current = listOf(it) },
                    onDragEnd = { strokes += current; current = emptyList() },
                ) { change, _ -> current = current + change.position }
            },
    ) {
        size = this.size
        for (s in strokes + listOf(current)) {
            if (s.size < 2) continue
            val path = Path().apply { moveTo(s[0].x, s[0].y); s.drop(1).forEach { lineTo(it.x, it.y) } }
            drawPath(path, Color.Black, style = Stroke(3 * density))
        }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = { strokes.clear() }) { Text(stringResource(R.string.pdf_clear)) }
        Button(onClick = { onDone(drawnPng(strokes, size)) }, enabled = strokes.isNotEmpty(), modifier = Modifier.testTag("pdf-sign-use")) {
            Text(stringResource(R.string.pdf_use))
        }
    }
}

/** A name typed and set in a handwriting face, then Use. */
@Composable
private fun TypePad(onDone: (ByteArray) -> Unit) {
    var name by remember { mutableStateOf("") }
    OutlinedTextField(name, { name = it }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("pdf-sign-name"))
    Button(onClick = { onDone(typedPng(name.trim())) }, enabled = name.isNotBlank(), modifier = Modifier.testTag("pdf-sign-use")) {
        Text(stringResource(R.string.pdf_use))
    }
}

/** The bar while placing: the certificate and Sign. */
@Composable
fun SignBar(state: SignState, onSign: () -> Unit, onCancel: () -> Unit) {
    val certs = state.certificates
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().testTag("pdf-sign-bar")) {
        Column(Modifier.padding(horizontal = Gutter, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val choices = buildList {
                    if (certs?.own == true) add(SignWith.OWN to R.string.pdf_with_own)
                    if (certs?.hearth == true) add(SignWith.HEARTH to R.string.pdf_with_hearth)
                    add(SignWith.PICTURE to R.string.pdf_with_picture)
                }
                for ((w, label) in choices) {
                    FilterChip(selected = state.with == w, onClick = { state.with = w }, label = { Text(stringResource(label)) },
                        modifier = Modifier.testTag("pdf-sign-with-${w.name.lowercase()}"))
                }
            }
            if (state.with != SignWith.PICTURE) {
                val context = LocalContext.current
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.pdf_sign_name_date), Modifier.weight(1f))
                    Switch(checked = state.nameDate, onCheckedChange = { state.setNameDate(context, it) }, modifier = Modifier.testTag("pdf-sign-name-date"))
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = onCancel) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) }
                Button(onClick = onSign, enabled = state.place != null && !state.busy, modifier = Modifier.testTag("pdf-sign-go")) {
                    Text(stringResource(R.string.pdf_sign))
                }
            }
        }
    }
}

/** The drawn strokes as a PNG on a clear ground, cropped to them. */
private fun drawnPng(strokes: List<List<Offset>>, size: androidx.compose.ui.geometry.Size): ByteArray {
    val pts = strokes.flatten()
    val pad = 8f
    val x0 = max(0f, pts.minOf { it.x } - pad)
    val y0 = max(0f, pts.minOf { it.y } - pad)
    val x1 = min(size.width, pts.maxOf { it.x } + pad)
    val y1 = min(size.height, pts.maxOf { it.y } + pad)
    val bitmap = Bitmap.createBitmap(max(1, (x1 - x0).toInt()), max(1, (y1 - y0).toInt()), Bitmap.Config.ARGB_8888)
    val canvas = android.graphics.Canvas(bitmap)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = android.graphics.Color.BLACK
        style = Paint.Style.STROKE
        strokeWidth = 6f
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    for (s in strokes) {
        if (s.size < 2) continue
        val path = android.graphics.Path().apply { moveTo(s[0].x - x0, s[0].y - y0); s.drop(1).forEach { lineTo(it.x - x0, it.y - y0) } }
        canvas.drawPath(path, paint)
    }
    return bitmap.png()
}

/** A typed name set in the system's handwriting face, as a PNG. */
private fun typedPng(name: String): ByteArray {
    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = android.graphics.Color.BLACK
        textSize = 96f
        typeface = Typeface.create("cursive", Typeface.NORMAL)
    }
    val w = paint.measureText(name).toInt() + 32
    val fm = paint.fontMetrics
    val h = (fm.descent - fm.ascent).toInt() + 16
    val bitmap = Bitmap.createBitmap(max(1, w), max(1, h), Bitmap.Config.ARGB_8888)
    android.graphics.Canvas(bitmap).drawText(name, 16f, 8f - fm.ascent, paint)
    return bitmap.png()
}

private fun Bitmap.png(): ByteArray = ByteArrayOutputStream().also { compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
