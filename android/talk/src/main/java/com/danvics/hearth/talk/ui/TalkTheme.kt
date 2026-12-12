package com.danvics.hearth.talk.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import com.danvics.hearth.core.paletteOf
import com.danvics.hearth.ui.HearthTheme

/**
 * Hearth Talk's look (docs/design.md, Hearth Talk; the Telegram-style look
 * Maintainer approved on 2026-12-12): Hearth's theme (type, corners, the
 * account's accent through the core's paletteOf) with Material 3's tonal
 * neutrals and the chat's own colours: a wallpaper behind the chat, a
 * solid header in the accent (light) or the bar's dark, one's own bubbles
 * solid in the accent with white words, the others' on the surface. Every colour that follows the accent is derived from the
 * account's palette, so an organisation's colour repaints Talk as it
 * repaints Hearth.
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
    /** The wallpaper's ground, its soft washes and its doodles. */
    val ground: Color,
    val washes: List<Color>,
    val doodle: Color,
    /** The chat's header: solid (the accent in light, the bar in dark), and its words. */
    val header: Color,
    val onHeader: Color,
    val onHeaderMuted: Color,
    /** The composer's solid bar and its field. */
    val bar: Color,
    val field: Color,
    /** Discard and the recording's dot. */
    val danger: Color,
    /** Senders' names in a group: one colour per person. */
    val names: List<Color>,
    /** One's own bubble: the accent, solid, white words on it. */
    val own: Color,
    val ownText: Color,
    val ownMeta: Color,
    /** What marks something in one's own bubble (a quote's bar and name,
     *  read ticks, a played bar): the accent on the light tint, white on
     *  the dark one, where the accent would not read. */
    val ownMark: Color,
    /** The others' bubbles: the surface. */
    val other: Color,
    val otherText: Color,
    val otherMeta: Color,
    /** A quote, a card or code inside a bubble: a wash of the text's colour. */
    val quoteOwn: Color,
    val quoteOther: Color,
    /** A hairline inside a bubble (a rule, a table's lines). */
    val line: Color,
    /** A voice note's bars (not played: in one's own bubble, in others'; played in others'). */
    val waveOwn: Color,
    val wave: Color,
    val wavePlayed: Color,
    val reaction: Color,
    val reactionRing: Color,
    /** A day's pill on the ground, and its words. */
    val dayFill: Color,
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
 * One's own bubble is a tint of the brand (or of the accent where white
 * text on the brand would not read).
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
            ground = hex("#d6e6e9"), washes = listOf(hex("#d8ecf3"), hex("#cfe7de"), hex("#e6ead3"), hex("#cddff0")),
            doodle = hex("#184656").copy(alpha = 0.14f),
            header = fill, onHeader = Color.White, onHeaderMuted = Color.White.copy(alpha = 0.78f),
            bar = hex("#ffffff"), field = hex("#ffffff"), danger = hex("#e0383e"),
            names = listOf(hex("#d0620f"), hex("#2f8a3d"), hex("#8a4fc8"), hex("#1f7ab8")),
            own = fill,
            ownText = Color.White, ownMeta = Color.White.copy(alpha = 0.78f), ownMark = Color.White,
            other = hex("#ffffff"), otherText = hex("#1a1a1a"), otherMeta = Color.Black.copy(alpha = 0.45f),
            quoteOwn = Color.White.copy(alpha = 0.16f), quoteOther = Color.Black.copy(alpha = 0.06f),
            line = Color.Black.copy(alpha = 0.16f),
            waveOwn = Color.White.copy(alpha = 0.45f), wave = hex("#b4bcc6"), wavePlayed = fill,
            reaction = hex("#ffffff"), reactionRing = hex("#d6e6e9"),
            dayFill = hex("#1c4054").copy(alpha = 0.36f), dayText = Color.White,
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
            ground = hex("#0d171f"), washes = listOf(hex("#13283a"), hex("#11292a"), hex("#1a2133"), hex("#0d171f")),
            doodle = hex("#a0d2eb").copy(alpha = 0.075f),
            header = hex("#1c2732"), onHeader = Color.White, onHeaderMuted = hex("#8b9aa8"),
            bar = hex("#1c2732"), field = hex("#1c2732"), danger = hex("#ff453a"),
            names = listOf(hex("#f2994a"), hex("#6fcf7a"), hex("#c39bf2"), hex("#5cb3e3")),
            own = lerp(darkAccent, Color.Black, 0.35f),
            ownText = Color.White, ownMeta = Color.White.copy(alpha = 0.66f), ownMark = Color.White,
            other = hex("#1f2c38"), otherText = Color.White, otherMeta = Color.White.copy(alpha = 0.45f),
            quoteOwn = Color.White.copy(alpha = 0.12f), quoteOther = Color.White.copy(alpha = 0.06f),
            line = Color.White.copy(alpha = 0.16f),
            waveOwn = Color.White.copy(alpha = 0.45f), wave = hex("#5d6470"), wavePlayed = darkAccent,
            reaction = hex("#1f2c38"), reactionRing = hex("#0d171f"),
            dayFill = Color.Black.copy(alpha = 0.42f), dayText = Color.White,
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
