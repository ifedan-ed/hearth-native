package com.danvics.hearth.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import com.danvics.hearth.core.Palette
import com.danvics.hearth.core.paletteOf
import com.danvics.hearth.design.Tokens

/**
 * Material 3 in Hearth's colours: the neutral surfaces, text and status
 * colours are the web's tokens (design/tokens.json, generated into
 * [Tokens]); the instance's primary colour is an accent only, through the
 * core's [paletteOf], the web's own derivation (readable on every surface,
 * light and dark). Dynamic colour is off: the wallpaper does not repaint
 * Hearth.
 *
 * [primary] is the account's `#rrggbb`; empty (signed out) gives Hearth's
 * own colour, as paletteOf does for anything that is not a colour.
 */
@Composable
fun HearthTheme(primary: String, content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val palette = remember(primary) { paletteOf(primary) }
    val scheme = remember(palette, dark) { if (dark) darkScheme(palette) else lightScheme(palette) }
    MaterialTheme(colorScheme = scheme, content = content)
}

/** `#rrggbb` as a colour. */
internal fun hex(s: String): Color = Color(0xFF000000 or s.removePrefix("#").toLong(16))

private fun c(v: Long) = Color(v)

internal fun lightScheme(p: Palette): ColorScheme = with(Tokens.Light) {
    lightColorScheme(
        primary = hex(p.accent), onPrimary = hex(p.accentText),
        primaryContainer = hex(p.accentSoft), onPrimaryContainer = hex(p.accentSoftText),
        inversePrimary = hex(p.darkAccent),
        secondary = hex(p.accent), onSecondary = hex(p.accentText),
        secondaryContainer = hex(p.accentSoft), onSecondaryContainer = hex(p.accentSoftText),
        tertiary = hex(p.accent), onTertiary = hex(p.accentText),
        tertiaryContainer = hex(p.accentSoft), onTertiaryContainer = hex(p.accentSoftText),
        background = c(pageBg), onBackground = c(text),
        surface = c(surface), onSurface = c(text),
        surfaceVariant = c(surface2), onSurfaceVariant = c(muted),
        // No tonal tint: surfaces stay the tokens' neutral greys.
        surfaceTint = c(surface),
        inverseSurface = c(text), inverseOnSurface = c(surface),
        error = c(danger), onError = c(onColour), errorContainer = c(dangerSoft), onErrorContainer = c(danger),
        outline = c(borderStrong), outlineVariant = c(borderDark),
        surfaceBright = c(surface), surfaceDim = c(surface3),
        surfaceContainerLowest = c(surface), surfaceContainerLow = c(surface),
        surfaceContainer = c(surface2), surfaceContainerHigh = c(surface2), surfaceContainerHighest = c(surface3),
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
        surfaceVariant = c(surface), onSurfaceVariant = c(muted),
        surfaceTint = c(pageBg),
        inverseSurface = c(text), inverseOnSurface = c(pageBg),
        error = c(danger), onError = c(pageBg), errorContainer = c(dangerSoft), onErrorContainer = c(danger),
        outline = c(borderStrong), outlineVariant = c(borderDark),
        surfaceBright = c(surface2), surfaceDim = c(pageBg),
        surfaceContainerLowest = c(pageBg), surfaceContainerLow = c(pageBg),
        surfaceContainer = c(surface), surfaceContainerHigh = c(surface2), surfaceContainerHighest = c(surface3),
    )
}

/** The favourite star's colour (the web's --favourite). */
@Composable
fun favouriteColour(): Color = if (isSystemInDarkTheme()) c(Tokens.Dark.favourite) else c(Tokens.Light.favourite)
