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
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBar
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

// The app's navigation (docs/design.md, "Navigation"): on phones
// Material's own bottom navigation bar with the main places, the New
// button floating above the content's end, search at the top of the
// screens (Google's Files and Drive); on tablets a sidebar with every
// place.

/** One place in the navigation: its outline icon, and the filled one it
 *  takes while open. */
@Immutable
data class NavItem(val key: String, val label: String, val icon: Int, val iconOn: Int, val tag: String)

/**
 * The phones' bottom bar: Material 3's NavigationBar, the open place in
 * the indicator with its icon filled. Labels always show (Material's rule
 * for 3 to 5 places), growing with the font size up to 1.3 times as
 * Google's own bars stop theirs (at 2.0 five labels were cut to "Ho…").
 */
@Composable
fun BottomBar(items: List<NavItem>, selected: String, onSelect: (NavItem) -> Unit) {
    val labelSize = with(LocalDensity.current) {
        (MaterialTheme.typography.labelMedium.fontSize.value * min(fontScale, MAX_LABEL_SCALE)).dp.toSp()
    }
    NavigationBar(containerColor = hearthColours.fill) {
        for (item in items) {
            val on = item.key == selected
            NavigationBarItem(
                selected = on,
                onClick = { onSelect(item) },
                icon = { Icon(painterResource(if (on) item.iconOn else item.icon), null, Modifier.size(24.dp)) },
                label = { Text(item.label, fontSize = labelSize, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                modifier = Modifier.testTag(item.tag),
            )
        }
    }
}

/** How far the bar's labels follow the font size. */
private const val MAX_LABEL_SCALE = 1.3f

/** The New button: Material's floating action button, at the content's
 *  bottom end above the bar. */
@Composable
fun NewButton(label: String, tag: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    FloatingActionButton(onClick = onClick, modifier = modifier.testTag(tag)) {
        Icon(painterResource(R.drawable.ic_add), label, Modifier.size(24.dp))
    }
}

/**
 * The search bar at the top of Home, as Google's Drive and Files head
 * theirs: a full-width pill with the search icon, "Search", and the
 * account's button at its end. A tap opens Files' search.
 */
@Composable
fun TopSearchBar(onClick: () -> Unit, modifier: Modifier = Modifier, end: @Composable () -> Unit) {
    val lead = LocalLeadButton.current
    Surface(
        onClick = onClick,
        modifier = modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = 16.dp, vertical = 8.dp)
            .heightIn(min = 56.dp).testTag("search-anything"),
        shape = CircleShape,
        color = hearthColours.fill,
    ) {
        Row(Modifier.padding(start = if (lead != null) 6.dp else 18.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            // The bar's leading button (the Copilot) in the search icon's place.
            if (lead != null) {
                lead()
                Spacer(Modifier.width(4.dp))
            } else {
                Icon(painterResource(R.drawable.ic_search), null, Modifier.size(22.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.width(14.dp))
            }
            Text(
                stringResource(R.string.search), style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.weight(1f),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            end()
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

/**
 * The button on the leading side of a main place's bar (Home, Files,
 * Notes, the Library): the Copilot (plan section 0). The shell provides it
 * around those places only; null elsewhere.
 */
val LocalLeadButton = androidx.compose.runtime.staticCompositionLocalOf<(@Composable () -> Unit)?> { null }
