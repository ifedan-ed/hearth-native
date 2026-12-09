package com.danvics.hearth.aloud

import com.danvics.hearth.shared.R as SharedR
import android.speech.tts.TextToSpeech
import android.speech.tts.Voice
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.SpeechSettings
import java.util.Locale
import kotlin.math.roundToInt

/**
 * Settings > Reader: read aloud's voice (the system's voices installed
 * for [language], the book's, or the phone's own language; none chosen:
 * the system's voice) and its speed (0.5 to 3), kept on this device by
 * the core.
 */
@Composable
fun ReaderSettings(core: HearthInterface, language: String = Locale.getDefault().toLanguageTag()) {
    val context = LocalContext.current
    var settings by remember { mutableStateOf(read(core)) }
    var voices by remember { mutableStateOf<List<Voice>>(emptyList()) }
    var picking by remember { mutableStateOf(false) }
    // The engine's voices, read once it has started; let go with the screen.
    DisposableEffect(Unit) {
        var tts: TextToSpeech? = null
        tts = TextToSpeech(context.applicationContext) { status ->
            if (status == TextToSpeech.SUCCESS) tts?.let { voices = AndroidSpeech.voices(it, language) }
        }
        onDispose { tts?.shutdown() }
    }
    val save = { s: SpeechSettings ->
        settings = s
        try {
            core.readerSetSpeech(s)
        } catch (e: CoreException) {
            // Signed out under it: the screen is going.
        }
        // A run going hears it for its next piece.
        Aloud.current?.settings()
    }

    val chosen = voices.firstOrNull { it.name == settings.voice }
    ListItem(
        headlineContent = { Text(stringResource(R.string.voice)) },
        supportingContent = { Text(chosen?.let(AndroidSpeech::label) ?: stringResource(R.string.system_voice)) },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
        modifier = Modifier.clickable { picking = true }.testTag("reader-voice"),
    )
    var speed by remember { mutableFloatStateOf(settings.speed.toFloat()) }
    ListItem(
        // The value sits on the label's line in the size of the other
        // rows' values (Version's), and the slider below has the row's
        // whole width: as the row's trailing content it was drawn in the
        // smallest label size, beside the slider's end.
        headlineContent = {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.speed), Modifier.weight(1f))
                Text(
                    stringResource(R.string.speed_x, trim(speed)),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.testTag("reader-speed-value"),
                )
            }
        },
        supportingContent = {
            Slider(
                value = speed,
                onValueChange = { speed = (it * 4).roundToInt() / 4f },
                onValueChangeFinished = { save(settings.copy(speed = speed.toDouble())) },
                valueRange = 0.5f..3f,
                steps = 9,
                modifier = Modifier.testTag("reader-speed"),
            )
        },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
    )

    if (picking) {
        AlertDialog(
            onDismissRequest = { picking = false },
            title = { Text(stringResource(R.string.voice)) },
            text = {
                LazyColumn(Modifier.heightIn(max = 420.dp).testTag("voices")) {
                    item { VoiceRow(stringResource(R.string.system_voice), settings.voice.isEmpty(), "voice:system") { save(settings.copy(voice = "")); picking = false } }
                    items(voices, key = { it.name }) { v ->
                        VoiceRow(AndroidSpeech.label(v), v.name == settings.voice, "voice:${v.name}") { save(settings.copy(voice = v.name)); picking = false }
                    }
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = { picking = false }) { Text(stringResource(SharedR.string.cancel)) } },
        )
    }
}

@Composable
private fun VoiceRow(label: String, selected: Boolean, tag: String, onClick: () -> Unit) {
    ListItem(
        headlineContent = { Text(label, style = MaterialTheme.typography.bodyLarge) },
        leadingContent = { RadioButton(selected = selected, onClick = null) },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick).testTag(tag),
    )
}

/** A speed as people write it: "1", "1.25", "0.5". */
private fun trim(f: Float): String = if (f == f.toInt().toFloat()) f.toInt().toString() else "%.2f".format(Locale.ROOT, f).trimEnd('0')

private fun read(core: HearthInterface): SpeechSettings = try {
    core.readerSpeech()
} catch (e: CoreException) {
    SpeechSettings("", 1.0)
}
