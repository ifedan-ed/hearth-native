package com.danvics.hearth.tasks

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.SectionTitle
import com.danvics.hearth.ui.tagsAsIds

/** What another tasks app signs in to Hearth with, and the way to the web
 *  page where its app password is made. */
class TasksAccess(val origin: String, val username: String, val onAppPasswords: () -> Unit) {
    /** Hearth's CalDAV address: the one every app takes, those that do not
     *  look one up from the server's name too. */
    val address: String get() = "$origin/remote.php/dav/"
}

/**
 * Hearth's tasks in another app (Tasks.org, or DAVx⁵ with Tasks.org or
 * jtx Board): the address and username to copy, the app password's page,
 * and the steps of each way, as the manual's Phone apps page has them.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OtherAppSheet(access: TasksAccess, onDismiss: () -> Unit) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Column(Modifier.tagsAsIds().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = 16.dp).testTag("other-app")) {
            Text(stringResource(R.string.other_tasks_app), style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(horizontal = Gutter, vertical = 8.dp))
            Copyable(stringResource(R.string.address), access.address, "other-app-address")
            Copyable(stringResource(R.string.username), access.username, "other-app-user")
            FilledTonalButton(
                onClick = { onDismiss(); access.onAppPasswords() },
                modifier = Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp).testTag("other-app-password"),
            ) { Text(stringResource(R.string.create_app_password)) }
            Steps("Tasks.org", listOf(R.string.tasksorg_1, R.string.tasksorg_2, R.string.tasksorg_3))
            Steps("DAVx⁵", listOf(R.string.davx5_1, R.string.davx5_2, R.string.davx5_3, R.string.davx5_4))
        }
    }
}

/** A value to type into the other app, with Copy. */
@Composable
private fun Copyable(label: String, value: String, tag: String) {
    val context = LocalContext.current
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = Gutter, end = 4.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(value, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.testTag(tag))
        }
        val copy = stringResource(R.string.copy)
        IconButton(onClick = { copy(context, label, value) }, modifier = Modifier.testTag("$tag-copy").semantics { contentDescription = "$copy: $label" }) {
            Icon(painterResource(R.drawable.ic_copy), null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

private fun copy(context: Context, label: String, value: String) {
    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(label, value))
}

/** One app's way, its steps numbered. */
@Composable
private fun Steps(app: String, steps: List<Int>) {
    SectionTitle(app)
    steps.forEachIndexed { i, step ->
        Row(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.size(24.dp).background(MaterialTheme.colorScheme.surfaceContainerHighest, CircleShape), contentAlignment = Alignment.Center) {
                Text("${i + 1}", style = MaterialTheme.typography.labelMedium)
            }
            Text(stringResource(step), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        }
    }
}
