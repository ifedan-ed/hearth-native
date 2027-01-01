package com.danvics.hearth.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.core.Palette
import com.danvics.hearth.core.paletteOf
import com.danvics.hearth.design.Tokens

/**
 * Material 3 in Hearth's look (docs/design.md): the web's tokens
 * (design/tokens.json, generated into [Tokens]) for the neutral surfaces,
 * text and status colours; the instance's primary colour as an accent
 * only, through the core's [paletteOf], the web's own derivation
 * (readable on every surface, light and dark); Fluent 2's type ramp on
 * the system font; Fluent's corners. Dynamic colour is off: the wallpaper
 * does not repaint Hearth.
 *
 * [primary] is the account's `#rrggbb`; empty (signed out) gives Hearth's
 * own colour, as paletteOf does for anything that is not a colour.
 */
@Composable
fun HearthTheme(primary: String, content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val palette = remember(primary) { paletteOf(primary) }
    val scheme = remember(palette, dark) { if (dark) darkScheme(palette) else lightScheme(palette) }
    val extra = if (dark) DarkExtra else LightExtra
    CompositionLocalProvider(LocalHearthColours provides extra) {
        MaterialTheme(colorScheme = scheme, typography = HearthType, shapes = HearthShapes, content = content)
    }
}

/**
 * The colours Material 3's scheme has no slot for (docs/design.md,
 * "Colour"): the soft fill of cards, round actions and the search field,
 * the floating bar's edge, a folder's blue, the favourite star.
 */
@Immutable
data class HearthColours(
    /** Cards, round actions, the search field: one quiet step off the page. */
    val fill: Color,
    /** A fill pressed or selected (the open tab's pill). */
    val fillStrong: Color,
    /** The hairline edge of floating bars and cards. */
    val edge: Color,
    /** A folder's icon. */
    val folder: Color,
    /** A favourite's star. */
    val favourite: Color,
    /** Something done: a finished task's tick (the web's --ok). */
    val ok: Color,
)

private val LightExtra = HearthColours(
    fill = c(Tokens.Light.surface2), fillStrong = c(Tokens.Light.surface3), edge = c(Tokens.Light.borderDark),
    folder = Color(0xFF3DA0D6), favourite = c(Tokens.Light.favourite), ok = c(Tokens.Light.ok),
)

// Dark fill: Fluent's colorNeutralBackground2 (#1f1f1f), one step above
// the page (#141414); the web's --surface (#292929) is a raised panel and
// reads too bright for a card resting on the page.
private val DarkExtra = HearthColours(
    fill = Color(0xFF1F1F1F), fillStrong = c(Tokens.Dark.surface), edge = c(Tokens.Dark.border),
    folder = Color(0xFF5CAFDC), favourite = c(Tokens.Dark.favourite), ok = c(Tokens.Dark.ok),
)

/** The extra colours of the theme in use. */
val LocalHearthColours = staticCompositionLocalOf { LightExtra }

/** Shorthand for [LocalHearthColours]'s current value. */
val hearthColours: HearthColours
    @Composable get() = LocalHearthColours.current

/** `#rrggbb` as a colour. */
fun hex(s: String): Color = Color(0xFF000000 or s.removePrefix("#").toLong(16))

private fun c(v: Long) = Color(v)

/**
 * Fluent 2's type ramp (docs/design-system.md, "Type") on Material's
 * slots, in the system font (Roboto on Android). Semibold marks titles,
 * buttons and the open item; nothing else is bold. Phones read a step
 * larger than the web: list names and fields are 16 sp (Body2), not 14.
 */
private val HearthType = run {
    fun t(size: Int, line: Int, weight: FontWeight = FontWeight.Normal, tracking: Double = 0.0) =
        TextStyle(fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, letterSpacing = tracking.sp)
    Typography(
        // A screen's large title (Home, Files at the top level).
        displaySmall = t(32, 40, FontWeight.SemiBold, -0.4),
        headlineLarge = t(28, 36, FontWeight.SemiBold, -0.2),
        headlineMedium = t(24, 32, FontWeight.SemiBold),
        headlineSmall = t(20, 28, FontWeight.SemiBold),
        // The top bar's title.
        titleLarge = t(20, 28, FontWeight.SemiBold),
        titleMedium = t(16, 22, FontWeight.SemiBold),
        titleSmall = t(14, 20, FontWeight.SemiBold),
        bodyLarge = t(16, 22),
        bodyMedium = t(14, 20),
        bodySmall = t(12, 16),
        labelLarge = t(14, 20, FontWeight.SemiBold),
        labelMedium = t(12, 16, FontWeight.Medium),
        labelSmall = t(10, 14, FontWeight.Medium),
    )
}

/**
 * Corners: Fluent's 4 (fields, menus' items), 8 (menus, small cards), 12
 * (cards), 16 (dialogs, the large FAB), 28 (sheets' tops, pills).
 */
private val HearthShapes = Shapes(
    extraSmall = RoundedCornerShape(4.dp),
    small = RoundedCornerShape(8.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

// Light: content stands on white (--surface), as Outlook's and OneDrive's
// lists do; the web's grey page (--page-bg) is the fill of cards here.
internal fun lightScheme(p: Palette): ColorScheme = with(Tokens.Light) {
    lightColorScheme(
        primary = hex(p.accent), onPrimary = hex(p.accentText),
        primaryContainer = hex(p.accentSoft), onPrimaryContainer = hex(p.accentSoftText),
        inversePrimary = hex(p.darkAccent),
        secondary = hex(p.accent), onSecondary = hex(p.accentText),
        secondaryContainer = hex(p.accentSoft), onSecondaryContainer = hex(p.accentSoftText),
        tertiary = hex(p.accent), onTertiary = hex(p.accentText),
        tertiaryContainer = hex(p.accentSoft), onTertiaryContainer = hex(p.accentSoftText),
        background = c(surface), onBackground = c(text),
        surface = c(surface), onSurface = c(text),
        surfaceVariant = c(surface2), onSurfaceVariant = c(muted),
        // No tonal tint: surfaces stay the tokens' neutral greys.
        surfaceTint = c(surface),
        inverseSurface = c(text), inverseOnSurface = c(surface),
        error = c(danger), onError = c(onColour), errorContainer = c(dangerSoft), onErrorContainer = c(danger),
        outline = c(borderStrong), outlineVariant = c(border),
        scrim = Color(0x66000000),
        surfaceBright = c(surface), surfaceDim = c(surface3),
        // Menus, dialogs and sheets are white, lifted by their shadow.
        surfaceContainerLowest = c(surface), surfaceContainerLow = c(surface),
        surfaceContainer = c(surface), surfaceContainerHigh = c(surface), surfaceContainerHighest = c(surface2),
    )
}

internal fun darkScheme(p: Palette): ColorScheme = with(Tokens.Dark) {
    darkColorScheme(
        primary = hex(p.darkAccent), onPrimary = hex(p.darkAccentText),
        primaryContainer = hex(p.darkAccentSoft), onPrimaryContainer = hex(p.darkAccentSoftText),
        inversePrimary = hex(p.accent),
        secondary = hex(p.darkAccent), onSecondary = hex(p.darkAccentText),
        secondaryContainer = hex(p.darkAccentSoft), onSecondaryContainer = hex(p.darkAccentSoftText),
        tertiary = hex(p.darkAccent), onTertiary = hex(p.darkAccentText),
        tertiaryContainer = hex(p.darkAccentSoft), onTertiaryContainer = hex(p.darkAccentSoftText),
        background = c(pageBg), onBackground = c(text),
        surface = c(pageBg), onSurface = c(text),
        surfaceVariant = DarkExtra.fill, onSurfaceVariant = c(muted),
        surfaceTint = c(pageBg),
        inverseSurface = c(text), inverseOnSurface = c(pageBg),
        error = c(danger), onError = c(pageBg), errorContainer = c(dangerSoft), onErrorContainer = c(danger),
        outline = c(borderStrong), outlineVariant = c(border),
        scrim = Color(0x80000000),
        surfaceBright = c(surface2), surfaceDim = c(pageBg),
        // Menus, dialogs and sheets: the raised --surface.
        surfaceContainerLowest = c(pageBg), surfaceContainerLow = DarkExtra.fill,
        surfaceContainer = c(surface), surfaceContainerHigh = c(surface), surfaceContainerHighest = c(surface2),
    )
}

/** The favourite star's colour (the web's --favourite). */
@Composable
fun favouriteColour(): Color = hearthColours.favourite
