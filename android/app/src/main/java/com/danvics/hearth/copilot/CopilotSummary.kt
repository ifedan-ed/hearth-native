package com.danvics.hearth.copilot

import android.provider.Settings
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.danvics.hearth.R
import com.danvics.hearth.core.CopilotStepIcon
import com.danvics.hearth.core.CopilotSummaryRow
import com.danvics.hearth.ui.hearthColours

/**
 * The one live line while an answer is written: three small dots (the
 * moving one in the accent; still when the system's animations are off),
 * the running step's own words, a chevron. It changes in place; a tap
 * opens the Summary.
 */
@Composable
fun WorkingLine(label: String, onOpen: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 40.dp).clickable(role = Role.Button, onClick = onOpen).testTag("copilot-working"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dots()
        Spacer(Modifier.width(10.dp))
        Text(
            label, Modifier.weight(1f, fill = false), style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        Icon(painterResource(R.drawable.ic_chevron_right), null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Three dots; the lit one moves along them unless animations are off. */
@Composable
fun Dots() {
    val context = LocalContext.current
    val still = remember {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
    val lit = if (still) {
        0f
    } else {
        val t = rememberInfiniteTransition("dots")
        val v by t.animateFloat(0f, 3f, infiniteRepeatable(tween(1200), RepeatMode.Restart), label = "lit")
        v
    }
    val accent = MaterialTheme.colorScheme.primary
    val quiet = MaterialTheme.colorScheme.outline
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        for (i in 0 until 3) {
            val on = lit.toInt() == i
            Box(Modifier.size(6.dp).background(if (on) accent else quiet, CircleShape))
        }
    }
}

/**
 * The Summary of a turn's workings: a sheet on phones, a dialog on
 * tablets, "Summary" and Close over a timeline of the steps that did not
 * fail (each titled by what it did, its own line under it) and the
 * thoughts (the first line; the whole on a tap), "Thinking…" last while
 * it works. It reads the turn as it streams, so it moves on while open.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SummarySheet(rows: List<CopilotSummaryRow>, wide: Boolean, onClose: () -> Unit) {
    val body: @Composable () -> Unit = {
        Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("copilot-summary")) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.copilot_summary), style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
                TextButton(onClick = onClose, modifier = Modifier.testTag("copilot-summary-close")) { Text(stringResource(R.string.close)) }
            }
            LazyColumn(Modifier.padding(top = 8.dp, bottom = 16.dp)) {
                itemsIndexed(rows) { i, r -> TimelineRow(r, last = i == rows.lastIndex) }
            }
        }
    }
    if (wide) {
        Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(Modifier.widthIn(max = 520.dp).padding(24.dp), shape = MaterialTheme.shapes.extraLarge) {
                Box(Modifier.padding(top = 12.dp)) { body() }
            }
        }
    } else {
        ModalBottomSheet(onDismissRequest = onClose) {
            Box(Modifier.navigationBarsPadding()) { body() }
        }
    }
}

/** One row of the timeline: its mark on the line, its words beside it. */
@Composable
private fun TimelineRow(r: CopilotSummaryRow, last: Boolean) {
    var open by rememberSaveable { mutableStateOf(false) }
    val rest = (r as? CopilotSummaryRow.Thought)?.rest.orEmpty()
    val line = MaterialTheme.colorScheme.outlineVariant
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min).clickable(enabled = rest.isNotEmpty()) { open = !open }) {
        Box(Modifier.width(36.dp).fillMaxHeight(), contentAlignment = Alignment.TopCenter) {
            if (!last) Box(Modifier.padding(top = 28.dp).width(1.dp).fillMaxHeight().background(line))
            when (r) {
                is CopilotSummaryRow.Step -> Surface(Modifier.size(28.dp), shape = CircleShape, color = hearthColours.fill) {
                    Box(contentAlignment = Alignment.Center) {
                        Icon(painterResource(iconOf(r.icon)), null, Modifier.size(16.dp).alpha(if (r.running) 0.6f else 1f))
                    }
                }
                else -> Box(Modifier.padding(top = 10.dp).size(8.dp).background(MaterialTheme.colorScheme.outline, CircleShape))
            }
        }
        Column(Modifier.weight(1f).padding(start = 8.dp, top = 4.dp, bottom = 16.dp)) {
            when (r) {
                is CopilotSummaryRow.Step -> {
                    Text(r.title, style = MaterialTheme.typography.bodyLarge)
                    if (r.subtitle.isNotEmpty()) {
                        Text(r.subtitle, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
                is CopilotSummaryRow.Thought -> {
                    Text(r.first, style = MaterialTheme.typography.bodyLarge, maxLines = if (open) Int.MAX_VALUE else 2, overflow = TextOverflow.Ellipsis)
                    if (open && rest.isNotEmpty()) {
                        Text(rest, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
                CopilotSummaryRow.Thinking -> Text(
                    stringResource(R.string.copilot_thinking), style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

/** A step's mark, by its kind of tool. */
private fun iconOf(i: CopilotStepIcon): Int = when (i) {
    CopilotStepIcon.GLOBE -> R.drawable.ic_globe
    CopilotStepIcon.SEARCH -> R.drawable.ic_search
    CopilotStepIcon.MAIL -> R.drawable.ic_app_mail
    CopilotStepIcon.CALENDAR -> R.drawable.ic_app_calendar
    CopilotStepIcon.PICTURE -> R.drawable.ic_image
    CopilotStepIcon.FILE -> R.drawable.ic_file
}
