package com.danvics.hearth.copilot

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CopilotSetup
import com.danvics.hearth.core.CopilotSetupChange
import com.danvics.hearth.core.CopilotVoiceModel
import com.danvics.hearth.core.CoreException
import kotlinx.coroutines.launch

/**
 * Settings' Copilot, as the web's settings page (Settings.tsx): Model,
 * Make pictures and Image model, Web search, Show steps ([ShowStepsRow]),
 * Instructions, Use memory and Memory, Read answers aloud and Voice, and
 * Uses (Mail, Files, Calendar, contacts and tasks, Notes) with Draft
 * replies to new mail. Each control saves when changed; the texts with
 * Save. [onProblem] says a failure.
 */
@Composable
fun CopilotSettings(model: CopilotModel, onProblem: (String) -> Unit) {
    var setup by remember { mutableStateOf<CopilotSetup?>(null) }
    var voices by remember { mutableStateOf<List<CopilotVoiceModel>>(emptyList()) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(model) {
        try {
            setup = model.core.setup()
            voices = try {
                model.core.voices()
            } catch (e: CoreException) {
                emptyList()
            }
        } catch (e: CoreException) {
            onProblem(e.words())
        }
    }
    val save: (CopilotSetupChange.() -> CopilotSetupChange) -> Unit = { f ->
        scope.launch {
            try {
                setup = model.core.setSetup(NONE.f())
                model.reloadPrefs()
            } catch (e: CoreException) {
                onProblem(e.words())
            }
        }
    }
    val s = setup
    Column(Modifier.fillMaxWidth().testTag("copilot-settings")) {
        if (s != null && s.available) {
            Choice(
                stringResource(R.string.copilot_settings_model), s.model,
                listOf("instance" to stringResource(R.string.copilot_default_model, s.defaultModel)) + s.models.map { it to it },
                "copilot-settings-model",
            ) { m -> save { copy(model = m) } }
            if (s.defaultImageModel.isNotEmpty()) {
                Toggle(stringResource(R.string.copilot_pictures), s.makePictures, "copilot-settings-pictures") { v -> save { copy(makePictures = v) } }
                if (s.makePictures) {
                    Choice(
                        stringResource(R.string.copilot_image_model), s.imageModel,
                        listOf("instance" to stringResource(R.string.copilot_default_model, s.defaultImageModel)) + s.imageModels.map { it to it },
                        "copilot-settings-image-model",
                    ) { m -> save { copy(imageModel = m) } }
                }
            }
            if (s.webSearchPossible) {
                Toggle(stringResource(R.string.copilot_web_search), s.webSearch, "copilot-settings-web") { v -> save { copy(webSearch = v) } }
            }
        }
        ShowStepsRow(model)
        if (s == null || !s.available) return@Column
        TextSetting(stringResource(R.string.copilot_instructions), s.instructions, "copilot-settings-instructions", clear = false) { t ->
            save { copy(instructions = t) }
        }
        Toggle(stringResource(R.string.copilot_use_memory), s.memoryOn, "copilot-settings-memory-on") { v -> save { copy(memoryOn = v) } }
        if (s.memoryOn) {
            TextSetting(stringResource(R.string.copilot_memory), s.memory, "copilot-settings-memory", clear = true) { t ->
                save { copy(memory = t) }
            }
        }
        if (voices.isNotEmpty()) {
            val chosen = if (s.voiceModel == "reader") "instance" else s.voiceModel
            Choice(
                stringResource(R.string.copilot_read_answers), chosen,
                listOf("instance" to stringResource(R.string.copilot_my_reader_voice)) + voices.map { it.name to it.name },
                "copilot-settings-voice-model",
            ) { m ->
                save {
                    if (m == "instance") copy(voiceModel = "reader", voice = "")
                    else copy(voiceModel = m, voice = voices.firstOrNull { it.name == m }?.voices?.firstOrNull()?.id.orEmpty())
                }
            }
            voices.firstOrNull { it.name == s.voiceModel }?.let { vm ->
                Choice(stringResource(R.string.copilot_voice), s.voice, vm.voices.map { it.id to it.label }, "copilot-settings-voice") { v ->
                    save { copy(voice = v) }
                }
            }
        }
        Text(
            stringResource(R.string.copilot_uses), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
        )
        Toggle(stringResource(R.string.copilot_use_mail), s.mail, "copilot-settings-mail") { v -> save { copy(mail = v) } }
        Toggle(stringResource(R.string.copilot_use_files), s.files, "copilot-settings-files") { v -> save { copy(files = v) } }
        Toggle(stringResource(R.string.copilot_use_calendar), s.calendar, "copilot-settings-calendar") { v -> save { copy(calendar = v) } }
        Toggle(stringResource(R.string.copilot_use_notes), s.notes, "copilot-settings-notes") { v -> save { copy(notes = v) } }
        if (s.mail) {
            Toggle(stringResource(R.string.copilot_draft_replies), s.draftReplies, "copilot-settings-drafts") { v -> save { copy(draftReplies = v) } }
        }
    }
}

/** A change of nothing, for one field to be set on. */
private val NONE = CopilotSetupChange(
    model = null, makePictures = null, imageModel = null, webSearch = null, steps = null, instructions = null,
    memoryOn = null, memory = null, voiceModel = null, voice = null, mail = null, files = null, calendar = null,
    notes = null, draftReplies = null,
)

@Composable
private fun Toggle(label: String, on: Boolean, tag: String, set: (Boolean) -> Unit) {
    ListItem(
        headlineContent = { Text(label) },
        trailingContent = { Switch(on, set, Modifier.testTag(tag)) },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
    )
}

/** A choice among [options] (value to words), in a menu under its row. */
@Composable
private fun Choice(label: String, value: String, options: List<Pair<String, String>>, tag: String, set: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        ListItem(
            headlineContent = { Text(label) },
            supportingContent = { Text(options.firstOrNull { it.first == value }?.second ?: value) },
            colors = ListItemDefaults.colors(containerColor = Color.Transparent),
            modifier = Modifier.testTag(tag),
            trailingContent = { TextButton(onClick = { open = true }) { Text(stringResource(R.string.copilot_change)) } },
        )
        DropdownMenu(open, onDismissRequest = { open = false }) {
            options.forEach { (v, w) -> DropdownMenuItem(text = { Text(w) }, onClick = { open = false; set(v) }) }
        }
    }
}

/** A text kept on Hearth: its field and Save (and Empty for [clear]). */
@Composable
private fun TextSetting(label: String, value: String, tag: String, clear: Boolean, save: (String) -> Unit) {
    var text by remember(value) { mutableStateOf(value) }
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
        OutlinedTextField(text, { text = it }, label = { Text(label) }, minLines = 2, maxLines = 8, modifier = Modifier.fillMaxWidth().testTag(tag))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = { save(text.trim()) }, enabled = text != value, modifier = Modifier.testTag("$tag-save")) {
                Text(stringResource(R.string.save))
            }
            if (clear) {
                TextButton(onClick = { text = ""; save("") }, enabled = value.isNotEmpty()) { Text(stringResource(R.string.copilot_empty_memory)) }
            }
        }
    }
}
