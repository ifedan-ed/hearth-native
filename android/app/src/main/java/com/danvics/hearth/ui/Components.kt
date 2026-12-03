package com.danvics.hearth.ui

import com.danvics.hearth.shared.R as SharedR
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ripple
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R

// Hearth's shared pieces on Android (docs/design.md, "Components"): every
// screen builds from these and the theme, so a bar, a row or a card looks
// the same everywhere. The 16 dp gutter is [Gutter].

/** The space between a screen's edge and its content. */
val Gutter: Dp = 16.dp

/**
 * A screen's bar: [title] in Subtitle1 (20 sp semibold) on the page's own
 * colour (no fill, no shadow, no tint when scrolled), back when [onBack]
 * is given, then [actions].
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HearthTopBar(
    title: String,
    onBack: (() -> Unit)? = null,
    backTag: String = "back",
    actions: @Composable RowScope.() -> Unit = {},
) {
    val bg = MaterialTheme.colorScheme.background
    TopAppBar(
        title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        navigationIcon = {
            if (onBack != null) {
                IconButton(onClick = onBack, modifier = Modifier.testTag(backTag)) {
                    Icon(painterResource(R.drawable.ic_arrow_back), stringResource(SharedR.string.back))
                }
            }
        },
        actions = actions,
        colors = TopAppBarDefaults.topAppBarColors(containerColor = bg, scrolledContainerColor = bg),
    )
}

/**
 * A top-level screen's head (Home, More): its name large (32 sp), and its
 * [actions] grouped in one quiet pill at the right, as Dropbox and
 * OneDrive head their main screens.
 */
@Composable
fun LargeTitle(title: String, actions: (@Composable RowScope.() -> Unit)? = null) {
    Row(
        Modifier.fillMaxWidth().statusBarsPadding().padding(start = Gutter, end = Gutter, top = 12.dp, bottom = 8.dp).heightIn(min = 56.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(title, style = MaterialTheme.typography.displaySmall, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (actions != null) {
            Surface(shape = CircleShape, color = MaterialTheme.colorScheme.background, border = BorderStroke(1.dp, hearthColours.edge)) {
                Row(Modifier.padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically, content = actions)
            }
        }
    }
}

/**
 * A round quick action (Home's Upload photos, New folder): a 64 dp soft
 * circle with the icon, its label under it.
 */
@Composable
fun RoundAction(icon: Int, label: String, tag: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Column(
        modifier
            .widthIn(min = 72.dp)
            .clickable(interactionSource = null, indication = ripple(bounded = false, radius = 40.dp), onClick = onClick)
            .padding(vertical = 4.dp)
            .testTag(tag),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        // The circle is painted, not clipped: no layer for the renderer.
        Box(Modifier.size(64.dp).background(hearthColours.fill, CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), null, Modifier.size(26.dp), tint = MaterialTheme.colorScheme.onSurface)
        }
        Text(label, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center, maxLines = 2)
    }
}

/** A soft card: the fill colour, 20 dp corners, no edge, no shadow. */
@Composable
fun SoftCard(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(modifier, shape = RoundedCornerShape(20.dp), color = hearthColours.fill, content = content)
}

/** A section's heading inside a card or a list, with an optional action
 *  at its end ("See all"). */
@Composable
fun SectionTitle(text: String, action: (@Composable () -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().padding(start = Gutter, end = 4.dp, top = 12.dp, bottom = 4.dp).heightIn(min = 40.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
        action?.invoke()
    }
}

/** The person's initials in a round accent badge. */
@Composable
fun Avatar(name: String, size: Dp = 32.dp) {
    val initials = name.split(' ', '.', '_', '@').filter { it.isNotBlank() }.take(2).joinToString("") { it.take(1).uppercase() }.ifEmpty { "?" }
    Box(Modifier.size(size).background(MaterialTheme.colorScheme.primaryContainer, CircleShape), contentAlignment = Alignment.Center) {
        Text(
            initials,
            style = if (size >= 48.dp) MaterialTheme.typography.titleMedium else MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onPrimaryContainer,
        )
    }
}

/**
 * One line of a navigation list (More, Settings): an icon in the muted
 * colour at the gutter, the label at 56 dp, an optional [trailing]
 * (a chevron for a screen that opens). 56 dp tall.
 */
@Composable
fun NavRow(icon: Int?, label: String, tag: String, trailing: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = onClick).padding(horizontal = Gutter).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(painterResource(icon), null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Spacer(Modifier.width(16.dp))
        }
        Text(label, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        trailing?.invoke()
    }
}

/** The chevron of a row that opens a screen. */
@Composable
fun Chevron() {
    Icon(painterResource(R.drawable.ic_chevron_right), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
}

/**
 * An empty place: a 48 dp icon in the muted colour and one short label,
 * centred in what is left of the screen. Never a sentence of advice.
 */
@Composable
fun EmptyState(icon: Int, text: String, second: String? = null, modifier: Modifier = Modifier.fillMaxSize()) {
    Column(modifier.padding(24.dp), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(painterResource(icon), null, Modifier.size(48.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.size(12.dp))
        Text(text, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
        if (second != null) {
            Text(second, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
        }
    }
}
