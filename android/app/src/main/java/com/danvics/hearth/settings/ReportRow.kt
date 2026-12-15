package com.danvics.hearth.settings

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.platform.Diagnostics
import com.danvics.hearth.ui.NavRow
import com.danvics.hearth.shared.R as SharedR

/**
 * Settings' Report a problem: a tap opens a short box for the person's
 * words ("What went wrong?"); Send sends them with the app's problem log
 * to Hearth, and the row then says Sent, or Hearth's refusal. Offline,
 * the tap opens the system's share sheet with the same text. No log on
 * screen.
 */
@Composable
fun ReportRow(reporter: ProblemReporter, device: String) {
    val context = LocalContext.current
    val state by reporter.report.collectAsState()
    var asking by rememberSaveable { mutableStateOf(false) }
    NavRow(
        R.drawable.ic_info, stringResource(R.string.report_problem), "report-problem", wrap = true,
        trailing = {
            when (val s = state) {
                ReportState.Sending -> CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                ReportState.Sent -> Text(stringResource(R.string.report_sent), color = MaterialTheme.colorScheme.onSurfaceVariant)
                ReportState.Offline -> Text(stringResource(R.string.share), color = MaterialTheme.colorScheme.primary)
                is ReportState.Failed -> Text(s.message, color = MaterialTheme.colorScheme.error)
                ReportState.Idle -> {}
            }
        },
    ) {
        if (state == ReportState.Offline) share(context, reporter.lastText ?: Diagnostics.report(context)) else asking = true
    }
    if (asking) {
        var words by rememberSaveable { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { asking = false },
            title = { Text(stringResource(R.string.report_problem)) },
            text = {
                OutlinedTextField(
                    words, { words = it },
                    placeholder = { Text(stringResource(R.string.report_what)) },
                    minLines = 3, maxLines = 8,
                    modifier = Modifier.fillMaxWidth().testTag("report-words"),
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    asking = false
                    reporter.send(device, composeReport(words, Diagnostics.report(context)))
                }, modifier = Modifier.testTag("report-send")) { Text(stringResource(R.string.report_send)) }
            },
            dismissButton = { TextButton(onClick = { asking = false }) { Text(stringResource(SharedR.string.cancel)) } },
        )
    }
}

/** The report through the system's share sheet (no network). */
private fun share(context: Context, text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    context.startActivity(Intent.createChooser(send, null))
}
