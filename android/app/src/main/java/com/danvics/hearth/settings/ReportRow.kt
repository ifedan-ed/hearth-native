package com.danvics.hearth.settings

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.platform.Diagnostics
import com.danvics.hearth.ui.NavRow

/**
 * Settings' Report a problem: one tap sends the app's problem log to
 * Hearth; the row then says Sent, or Hearth's refusal. Offline, the tap
 * opens the system's share sheet with the same text. No log on screen.
 */
@Composable
fun ReportRow(reporter: ProblemReporter, device: String) {
    val context = LocalContext.current
    val state by reporter.report.collectAsState()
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
        if (state == ReportState.Offline) share(context, Diagnostics.report(context)) else reporter.send(device, Diagnostics.report(context))
    }
}

/** The report through the system's share sheet (no network). */
private fun share(context: Context, text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    context.startActivity(Intent.createChooser(send, null))
}
