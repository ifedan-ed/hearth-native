package com.danvics.hearth.pdf

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuAnchorType
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.PdfFieldInput
import com.danvics.hearth.core.PdfFieldKind
import com.danvics.hearth.core.PdfFormField
import com.danvics.hearth.ui.Gutter

/**
 * The bar that fills the form one field at a time, as the web's Fill &
 * Sign guide does: "2 of 5", the field's label, its control (text with
 * the keyboard's Next, a tick box, a choice of buttons, a list), and
 * Previous, Next and Done. Each value is filled through the core's
 * engine as one step (so Undo takes it back) when the person moves on.
 */
@Composable
fun FormBar(model: PdfModel, index: Int, onShow: (PdfFormField) -> Unit) {
    val order = model.fieldOrder
    val field = order.getOrNull(index) ?: return
    LaunchedEffect(field.name) { onShow(field) }
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().testTag("pdf-form-bar")) {
        Column(Modifier.padding(horizontal = Gutter, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(R.string.pdf_field_of, index + 1, order.size) + " · " + label(field) + if (field.required) " *" else "",
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                IconButton(onClick = { model.goToField(index - 1) }, enabled = index > 0, modifier = Modifier.testTag("pdf-field-previous")) {
                    Icon(painterResource(R.drawable.ic_chevron_up), stringResource(R.string.pdf_previous))
                }
                IconButton(onClick = { model.goToField(index + 1) }, enabled = index < order.size - 1, modifier = Modifier.testTag("pdf-field-next")) {
                    Icon(painterResource(R.drawable.ic_chevron_down), stringResource(R.string.pdf_next))
                }
                TextButton(onClick = { model.goToField(null) }, modifier = Modifier.testTag("pdf-field-done")) { Text(stringResource(R.string.done)) }
            }
            FieldControl(model, field, next = { model.goToField(if (index < order.size - 1) index + 1 else null) })
        }
    }
}

/** A field's name as a person reads it: its tooltip, else its name. */
private fun label(f: PdfFormField) = f.tooltip?.takeIf { it.isNotBlank() } ?: f.name

/** The control for [field]'s kind. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FieldControl(model: PdfModel, field: PdfFormField, next: () -> Unit) {
    when (field.kind) {
        PdfFieldKind.TEXT -> {
            val start = field.value.firstOrNull().orEmpty()
            var text by remember(field.name, start) { mutableStateOf(start) }
            val focus = remember { FocusRequester() }
            LaunchedEffect(field.name) { focus.requestFocus() }
            val commit = { if (text != start) model.fill(field.name, PdfFieldInput.Text(text)) }
            // The value goes in when the bar leaves this field too (with the
            // value it then holds, not the one it had when the field came).
            val latest by androidx.compose.runtime.rememberUpdatedState(commit)
            androidx.compose.runtime.DisposableEffect(field.name) { onDispose { latest() } }
            OutlinedTextField(
                value = text,
                onValueChange = { v -> text = field.maxLen?.let { v.take(it.toInt()) } ?: v },
                singleLine = !field.multiline,
                keyboardOptions = KeyboardOptions(imeAction = if (field.multiline) ImeAction.Default else ImeAction.Next),
                keyboardActions = KeyboardActions(onNext = { next() }),
                modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("pdf-field-text"),
            )
        }
        PdfFieldKind.CHECK_BOX -> {
            val on = field.value.firstOrNull().let { it != null && it != "Off" }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Checkbox(on, { model.fill(field.name, PdfFieldInput.Check(it)) }, Modifier.testTag("pdf-field-check"))
                Text(stringResource(R.string.pdf_tick))
            }
        }
        PdfFieldKind.RADIO -> {
            val chosen = field.value.firstOrNull()
            val states = field.widgets.mapNotNull { it.onState }.distinct()
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (s in states) {
                    FilterChip(
                        selected = s == chosen,
                        onClick = { model.fill(field.name, PdfFieldInput.Radio(s)) },
                        label = { Text(s) },
                        modifier = Modifier.testTag("pdf-field-radio-$s"),
                    )
                }
            }
        }
        PdfFieldKind.COMBO, PdfFieldKind.LIST -> {
            var open by remember(field.name) { mutableStateOf(false) }
            val shown = field.options.firstOrNull { it.export == field.value.firstOrNull() }?.label ?: field.value.firstOrNull().orEmpty()
            ExposedDropdownMenuBox(expanded = open, onExpandedChange = { open = it }) {
                OutlinedTextField(
                    value = shown,
                    onValueChange = {},
                    readOnly = true,
                    trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(open) },
                    modifier = Modifier.fillMaxWidth().menuAnchor(MenuAnchorType.PrimaryNotEditable).testTag("pdf-field-choice"),
                )
                ExposedDropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                    for (o in field.options) {
                        DropdownMenuItem(text = { Text(o.label) }, onClick = {
                            open = false
                            model.fill(field.name, PdfFieldInput.Choice(listOf(o.export)))
                        }, modifier = Modifier.testTag("pdf-option-${o.export}"))
                    }
                }
            }
        }
        PdfFieldKind.PUSH_BUTTON, PdfFieldKind.SIGNATURE -> Unit
    }
}
