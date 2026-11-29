package com.danvics.hearth.apps

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.Account
import com.danvics.hearth.core.AppLink
import com.danvics.hearth.ui.Avatar
import com.danvics.hearth.ui.Chevron
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.LargeTitle
import com.danvics.hearth.ui.NavRow

/**
 * More (phones): who is signed in (to Settings), then the account's other
 * apps as a plain list with their icons, then Settings. Never a grid of
 * tiles: each app opens as a screen of its own in the app's frame.
 */
@Composable
fun MoreScreen(account: Account, apps: List<AppLink>, onOpen: (AppLink) -> Unit, onSettings: () -> Unit) {
    val name = account.displayName.ifEmpty { account.username }
    LazyColumn(Modifier.fillMaxSize().testTag("more")) {
        item { LargeTitle(stringResource(R.string.more)) }
        item {
            Row(
                Modifier.fillMaxWidth().clickable(onClick = onSettings).padding(horizontal = Gutter, vertical = 12.dp).testTag("account"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Avatar(name, 48.dp)
                Column(Modifier.weight(1f).padding(start = 16.dp)) {
                    Text(name, style = MaterialTheme.typography.titleMedium)
                    Text(account.instanceName, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                Chevron()
            }
        }
        item { HorizontalDivider(Modifier.padding(vertical = 8.dp), color = MaterialTheme.colorScheme.outlineVariant) }
        items(apps, key = { it.id }) { app ->
            NavRow(AppDestinations.icon(app), app.name, "app:${app.id}", trailing = { Chevron() }) { onOpen(app) }
        }
        item { HorizontalDivider(Modifier.padding(vertical = 8.dp), color = MaterialTheme.colorScheme.outlineVariant) }
        item { NavRow(R.drawable.ic_settings, stringResource(R.string.settings), "settings-row", trailing = { Chevron() }, onClick = onSettings) }
    }
}
