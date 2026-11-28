package com.danvics.hearth.apps

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.AppLink

/**
 * The launcher: the account's apps in Hearth's order, as on the web. An
 * app this build cannot open yet is shown but not enabled.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AppsScreen(apps: List<AppLink>, onOpen: (AppDestination) -> Unit, accountButton: @Composable () -> Unit) {
    Scaffold(topBar = { TopAppBar(title = { Text(stringResource(R.string.apps)) }, actions = { accountButton() }) }) { padding ->
        LazyVerticalGrid(
            // Tiles grow with the text size, so a name never breaks mid-word.
            columns = GridCells.Adaptive(minSize = (84 * LocalDensity.current.fontScale).dp),
            modifier = Modifier.padding(padding).fillMaxSize().testTag("apps"),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            items(apps, key = { it.id }) { app ->
                val d = AppDestinations.of(app)
                AppTile(app, AppDestinations.openable(d)) { onOpen(d) }
            }
        }
    }
}

@Composable
private fun AppTile(app: AppLink, enabled: Boolean, onClick: () -> Unit) {
    val colours = MaterialTheme.colorScheme
    OutlinedCard(
        onClick = onClick,
        enabled = enabled,
        modifier = Modifier.fillMaxWidth().testTag("app:${app.id}"),
        border = BorderStroke(1.dp, colours.outlineVariant),
    ) {
        Column(
            Modifier.fillMaxWidth().padding(vertical = 16.dp, horizontal = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(painterResource(AppDestinations.icon(app)), null, Modifier.size(28.dp), tint = if (enabled) colours.primary else colours.onSurfaceVariant)
            Text(app.name, style = MaterialTheme.typography.labelLarge, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
