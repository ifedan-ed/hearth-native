package com.danvics.hearth.talk.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import com.danvics.hearth.core.paletteOf
import com.danvics.hearth.ui.HearthTheme

/**
 * Hearth Talk's look, direction B ("Airy", docs/design.md, Hearth Talk):
 * Hearth's theme (type, corners, the account's accent through the core's
 * paletteOf) with Material 3's tonal neutrals of the mockups and the
 * chat's own colours: the soft ground, the own bubbles' gradient, the
 * others' grey bubbles. Every colour that follows the accent is derived
 * from the account's palette, so an organisation's colour repaints Talk as
 * it repaints Hearth; with Hearth's blue the values are the mockups'.
 */
@Composable
fun TalkTheme(primary: String, content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val palette = remember(primary) { paletteOf(primary) }
    val colours = remember(palette, dark) {
        talkColours(dark, hex(palette.brand), hex(palette.accent), hex(palette.darkAccent))
    }
    HearthTheme(primary) {
        val scheme = MaterialTheme.colorScheme.copy(
            background = colours.page, surface = colours.page, onSurface = colours.text, onBackground = colours.text,
            onSurfaceVariant = colours.muted, surfaceVariant = colours.high,
            surfaceContainerLowest = colours.lowest, surfaceContainerLow = colours.low, surfaceContainer = colours.container,
            surfaceContainerHigh = colours.high, surfaceContainerHighest = colours.highest,
            primaryContainer = colours.soft, onPrimaryContainer = colours.onSoft,
            secondaryContainer = colours.indicator, onSecondaryContainer = colours.onIndicator,
            outline = colours.outline, outlineVariant = colours.divider,
        )
        MaterialTheme(colorScheme = scheme, typography = MaterialTheme.typography, shapes = MaterialTheme.shapes) {
            CompositionLocalProvider(LocalTalkColours provides colours, content = content)
        }
    }
}

/** The colours of Talk's screens (docs/design.md, Hearth Talk). */
@Immutable
data class TalkColours(
    val dark: Boolean,
    val page: Color,
    val lowest: Color,
    val low: Color,
    val container: Color,
    val high: Color,
    val highest: Color,
    val text: Color,
    val muted: Color,
    val outline: Color,
    val divider: Color,
    /** Links, the unread time, "online", "typing…". */
    val accent: Color,
    /** Filled accents: the microphone, unread badges, play buttons. */
    val accentFill: Color,
    val onAccentFill: Color,
    /** The New chat button, the attach sheet's round buttons. */
    val soft: Color,
    val onSoft: Color,
    /** The open tab's indicator. */
    val indicator: Color,
    val onIndicator: Color,
    val mutedBadge: Color,
    /** The chat's ground, top to bottom. */
    val ground: Brush,
    /** The chat's header: the ground's top colour, solid. */
    val header: Color,
    val own: Brush,
    val ownText: Color,
    val ownMeta: Color,
    val other: Color,
    val otherText: Color,
    val otherMeta: Color,
    val quoteOwn: Color,
    val quoteOther: Color,
    /** A voice note's bars on others' bubbles (not played, played). */
    val wave: Color,
    val wavePlayed: Color,
    val reaction: Color,
    val reactionRing: Color,
    val dayText: Color,
    /** Initials avatars: (fill, letters) pairs, picked from the name. */
    val tones: List<Pair<Color, Color>>,
)

val LocalTalkColours = staticCompositionLocalOf { talkColours(false, hex("#0f6cbd"), hex("#006da9"), hex("#2e99d3")) }

/** Shorthand for [LocalTalkColours]'s current value. */
val talkColours: TalkColours
    @Composable get() = LocalTalkColours.current

/**
 * Talk's colours for [dark] from the palette's [brand] (the organisation's
 * colour), [accent] (light theme's readable accent) and [darkAccent].
 * The own bubble runs from a lighter step of the brand to the brand (or to
 * the accent where white text on the brand would not read).
 */
fun talkColours(dark: Boolean, brand: Color, accent: Color, darkAccent: Color): TalkColours {
    val fill = if (contrast(brand, Color.White) >= 4.5f) brand else accent
    return if (!dark) {
        TalkColours(
            dark = false,
            page = hex("#f8f9fb"), lowest = hex("#ffffff"), low = hex("#f2f4f6"), container = hex("#eceef1"),
            high = hex("#e6e8eb"), highest = hex("#e0e2e5"),
            text = hex("#191c1e"), muted = hex("#41474d"), outline = hex("#71787e"), divider = hex("#dde1e6"),
            accent = accent, accentFill = fill, onAccentFill = Color.White,
            soft = lerp(fill, Color.White, 0.82f), onSoft = lerp(fill, Color.Black, 0.72f),
            indicator = lerp(fill, Color.White, 0.84f), onIndicator = lerp(fill, Color.Black, 0.8f),
            mutedBadge = hex("#8b9198"),
            ground = Brush.verticalGradient(0f to hex("#f3f8fd"), 0.42f to hex("#ffffff"), 1f to hex("#eef5fc")),
            header = hex("#f3f8fd"),
            own = Brush.verticalGradient(listOf(lerp(fill, darkAccent, 0.75f), fill)),
            ownText = Color.White, ownMeta = Color.White.copy(alpha = 0.72f),
            other = hex("#eceef1"), otherText = hex("#0a0a0a"), otherMeta = hex("#0a0a0a").copy(alpha = 0.42f),
            quoteOwn = Color.White.copy(alpha = 0.18f), quoteOther = Color.Black.copy(alpha = 0.05f),
            wave = hex("#b4bcc6"), wavePlayed = fill,
            reaction = hex("#ffffff"), reactionRing = hex("#f2f7fc"),
            dayText = hex("#3c3c43").copy(alpha = 0.6f),
            tones = listOf(
                hex("#dbe8f5") to hex("#1d4f7a"), hex("#e3e0f2") to hex("#4a3d7a"),
                hex("#d8ece6") to hex("#255a4a"), hex("#f2e4d6") to hex("#7a4a1d"),
            ),
        )
    } else {
        TalkColours(
            dark = true,
            page = hex("#111416"), lowest = hex("#0b0e10"), low = hex("#191c1e"), container = hex("#1d2022"),
            high = hex("#272a2d"), highest = hex("#323538"),
            text = hex("#e1e2e5"), muted = hex("#c1c7ce"), outline = hex("#8b9198"), divider = hex("#2c3034"),
            accent = darkAccent, accentFill = darkAccent, onAccentFill = lerp(darkAccent, Color.Black, 0.88f),
            soft = lerp(brand, Color.Black, 0.38f), onSoft = lerp(darkAccent, Color.White, 0.78f),
            indicator = hex("#34404d"), onIndicator = hex("#d7e3f7"),
            mutedBadge = hex("#5b6168"),
            ground = Brush.verticalGradient(0f to hex("#060b11"), 0.45f to hex("#000000"), 1f to hex("#06101a")),
            header = hex("#060b11"),
            own = Brush.verticalGradient(listOf(darkAccent, lerp(darkAccent, fill, 0.85f))),
            ownText = Color.White, ownMeta = Color.White.copy(alpha = 0.72f),
            other = hex("#222326"), otherText = Color.White, otherMeta = Color.White.copy(alpha = 0.45f),
            quoteOwn = Color.White.copy(alpha = 0.18f), quoteOther = Color.White.copy(alpha = 0.07f),
            wave = hex("#5d6470"), wavePlayed = darkAccent,
            reaction = hex("#2a2b2f"), reactionRing = hex("#03070c"),
            dayText = hex("#ebebf5").copy(alpha = 0.55f),
            tones = listOf(
                hex("#1d3a55") to hex("#cfe3f6"), hex("#33304f") to hex("#ddd8f6"),
                hex("#1f3f36") to hex("#cfeee3"), hex("#4a3626") to hex("#f6e1cc"),
            ),
        )
    }
}

/** `#rrggbb` as a colour. */
fun hex(s: String): Color = Color(0xFF000000 or s.removePrefix("#").toLong(16))

/** WCAG's contrast ratio of two colours. */
fun contrast(a: Color, b: Color): Float {
    val (hi, lo) = listOf(a.luminance(), b.luminance()).sortedDescending()
    return (hi + 0.05f) / (lo + 0.05f)
}
