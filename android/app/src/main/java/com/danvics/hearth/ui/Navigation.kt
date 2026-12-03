package com.danvics.hearth.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ripple
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import kotlin.math.min

// The app's navigation (docs/design.md, "Navigation"): on phones a pill of
// the main places floating over the foot of the screen, the round New
// button beside it and the search field above it (Dropbox's shape); on
// tablets a sidebar with every place.

/** One place in the navigation: its outline icon, and the filled one it
 *  takes while open. */
@Immutable
data class NavItem(val key: String, val label: String, val icon: Int, val iconOn: Int, val tag: String)

/**
 * The phones' bar: [items] in a white pill with a hairline edge (no
 * shadow: the edge is enough on the page, and costs no blur per frame); the open one sits in a grey pill of its own, its icon
 * filled. Labels always show (Fluent's and Material's rule for 3 to 5
 * places).
 */
@Composable
fun PillBar(items: List<NavItem>, selected: String, onSelect: (NavItem) -> Unit, modifier: Modifier = Modifier) {
    Surface(
        modifier.height(64.dp),
        shape = CircleShape,
        color = MaterialTheme.colorScheme.background,
        border = BorderStroke(1.dp, hearthColours.edge),
    ) {
        // The labels grow with the font size up to 1.3 times, as Google's
        // own bars stop theirs: at 2.0 five labels in the pill were cut to
        // "Ho…", "Libr…". The places' names are still read whole.
        val labelSize = with(LocalDensity.current) {
            (MaterialTheme.typography.labelMedium.fontSize.value * min(fontScale, MAX_LABEL_SCALE)).dp.toSp()
        }
        Row(Modifier.padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            for (item in items) {
                val on = item.key == selected
                Column(
                    Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .background(if (on) hearthColours.fillStrong else MaterialTheme.colorScheme.background, CircleShape)
                        .clickable(interactionSource = null, indication = ripple(bounded = false, radius = 32.dp)) { onSelect(item) }
                        .semantics { this.selected = on; role = Role.Tab }
                        .testTag(item.tag),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    Icon(painterResource(if (on) item.iconOn else item.icon), null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.onSurface)
                    Spacer(Modifier.height(2.dp))
                    Text(
                        item.label, style = MaterialTheme.typography.labelMedium.copy(fontSize = labelSize), maxLines = 1,
                        overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurface,
                    )
                }
            }
        }
    }
}

/** How far the pill's labels follow the font size. */
private const val MAX_LABEL_SCALE = 1.3f

/** The round New button beside the pill: the accent, 64 dp. */
@Composable
fun PlusButton(label: String, tag: String, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        modifier = Modifier.size(64.dp).testTag(tag),
        shape = CircleShape,
        color = MaterialTheme.colorScheme.primary,
        contentColor = MaterialTheme.colorScheme.onPrimary,
        shadowElevation = 2.dp,
    ) {
        Box(contentAlignment = Alignment.Center) { Icon(painterResource(R.drawable.ic_add), label, Modifier.size(28.dp)) }
    }
}

/** The search field over the pill: a white pill that opens the search. */
@Composable
fun FloatingSearch(onClick: () -> Unit, modifier: Modifier = Modifier) {
    Surface(
        onClick = onClick,
        modifier = modifier.fillMaxWidth().height(52.dp).testTag("search-anything"),
        shape = CircleShape,
        color = MaterialTheme.colorScheme.background,
        border = BorderStroke(1.dp, hearthColours.edge),
    ) {
        Row(Modifier.padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_search), null, Modifier.size(22.dp), tint = MaterialTheme.colorScheme.onSurface)
            Spacer(Modifier.width(12.dp))
            Text(stringResource(R.string.search), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/**
 * The tablets' sidebar: Hearth's name, [main] (the places of the phones'
 * pill), [footer] (Settings) at the foot. The open place has the accent's
 * soft fill and a filled icon.
 */
@Composable
fun Sidebar(
    title: String,
    main: List<NavItem>,
    footer: List<NavItem>,
    selected: String,
    onSelect: (NavItem) -> Unit,
) {
    Column(Modifier.width(264.dp).fillMaxHeight().statusBarsPadding().padding(horizontal = 12.dp).testTag("sidebar")) {
        Text(title, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.padding(start = 12.dp, top = 16.dp, bottom = 12.dp))
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            main.forEach { SideItem(it, it.key == selected, onSelect) }
        }
        footer.forEach { SideItem(it, it.key == selected, onSelect) }
        Spacer(Modifier.height(12.dp))
    }
}

@Composable
private fun SideItem(item: NavItem, on: Boolean, onSelect: (NavItem) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 44.dp)
            .clip(RoundedCornerShape(8.dp))
            .background(if (on) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.background)
            .clickable { onSelect(item) }
            .semantics { this.selected = on }
            .padding(horizontal = 12.dp)
            .testTag(item.tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            painterResource(if (on) item.iconOn else item.icon), null, Modifier.size(22.dp),
            tint = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.width(14.dp))
        Text(
            item.label, maxLines = 1, overflow = TextOverflow.Ellipsis,
            style = if (on) MaterialTheme.typography.titleSmall.copy(fontSize = MaterialTheme.typography.bodyLarge.fontSize) else MaterialTheme.typography.bodyLarge,
            color = if (on) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface,
        )
    }
}
