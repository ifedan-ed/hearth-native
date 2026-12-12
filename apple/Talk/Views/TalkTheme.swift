// Hearth Talk's colours (docs/design.md, Hearth Talk; the Telegram-style
// look Maintainer approved on 2026-12-12): the chat's wallpaper, solid bubbles
// (one's own in the accent, white text on it), solid bars above and below,
// the badges, the initials' tones. The accent is the account's
// (HearthColours), so an organisation's colour repaints one's bubbles;
// everything else is written here once and read by every Talk view.

import HearthKit
import SwiftUI

enum TalkTheme {
    /// The wallpaper's ground (under its washes and doodles, ChatWallpaper).
    static let ground = themed(0xd6e6e9, 0x0d171f)
    /// The wallpaper's soft washes, light and dark.
    static let washes: [Color] = [themed(0xd8ecf3, 0x13283a), themed(0xcfe7de, 0x11292a), themed(0xe6ead3, 0x1a2133),
                                  themed(0xcddff0, 0x0d171f)]
    /// The wallpaper's doodles.
    static let doodle = Color(themedRGB(0x184656, 0xa0d2eb)).opacity(0.13)

    /// One's own bubble: the accent, solid (a little deeper in dark), with
    /// white words on it.
    static func own(_ accent: Color, _ scheme: ColorScheme) -> Color {
        scheme == .dark ? accent.mix(with: .black, by: 0.3) : accent
    }
    static let ownText = Color.white
    static let ownMeta = Color.white.opacity(0.78)
    /// What marks something inside one's own bubble (a quote's bar and
    /// name, read ticks, a played bar): white on the accent.
    static func ownMark(_ accent: Color, _ scheme: ColorScheme) -> Color { .white }
    /// The others' bubbles: the surface.
    static let other = themed(0xffffff, 0x262628)
    static let otherText = themed(0x1a1a1a, 0xffffff)
    static let otherMeta = Color(themedRGB(0x000000, 0xffffff)).opacity(0.45)
    /// A quote, a card or code inside a bubble: a wash of the text's colour.
    static let quoteOwn = Color.white.opacity(0.16)
    static let quoteOther = Color(themedRGB(0x000000, 0xffffff)).opacity(0.06)
    /// A hairline inside a bubble (a rule, a table's lines).
    static let line = Color(themedRGB(0x000000, 0xffffff)).opacity(0.16)
    /// A day's pill on the wallpaper (also a sticker's time), and its words.
    static let dayFill = Color(themedRGB(0x1c4054, 0x000000)).opacity(0.36)
    /// A voice note's bars, not yet played.
    static let waveOther = themed(0xb4bcc6, 0x5d6470)
    static let waveOwn = Color.white.opacity(0.45)
    /// The reaction chip and the ring of ground around it.
    static let reaction = themed(0xffffff, 0x2a2b2f)
    static let reactionRing = themed(0xf5f5f5, 0x141414)
    /// The day's name in its pill.
    static let day = Color.white
    /// A muted chat's badge.
    static let mutedBadge = themed(0xaeaeb2, 0x636366)
    /// The solid bars above and below a chat (no glass) and their hairline.
    static let bar = themed(0xf7f7f7, 0x1c1c1d)
    static let hair = Color(themedRGB(0x3c3c43, 0x545458)).opacity(0.35)
    /// The composer's field and its edge.
    static let field = themed(0xffffff, 0x060606)
    static let fieldEdge = themed(0xd6d6db, 0x38383a)
    /// Discard and the recording's dot.
    static let danger = themed(0xe0383e, 0xff453a)
    /// Senders' names in a group: one colour per person (by id).
    static func name(_ id: Int64) -> Color {
        let names: [(UInt32, UInt32)] = [(0xd0620f, 0xf2994a), (0x2f8a3d, 0x6fcf7a), (0x8a4fc8, 0xc39bf2), (0x1f7ab8, 0x5cb3e3)]
        let p = names[Int(id.magnitude % UInt64(names.count))]
        return themed(p.0, p.1)
    }
    /// A pinned chat's row, faintly shaded; the online dot.
    static let pinnedRow = themed(0xf2f3f6, 0x121213)
    static let online = themed(0x2fb34a, 0x3cc35a)
    /// The list's page.
    static let page = themed(0xffffff, 0x000000)
    /// The initials' four tones: background and letters (Initials.tone).
    static func tone(_ index: Int) -> (Color, Color) {
        let pairs: [(UInt32, UInt32, UInt32, UInt32)] = [
            (0xdbe8f5, 0x1d4f7a, 0x1d3a55, 0xcfe3f6), (0xe3e0f2, 0x4a3d7a, 0x33304f, 0xddd8f6),
            (0xd8ece6, 0x255a4a, 0x1f3f36, 0xcfeee3), (0xf2e4d6, 0x7a4a1d, 0x4a3626, 0xf6e1cc),
        ]
        let p = pairs[index % pairs.count]
        return (themed(p.0, p.2), themed(p.1, p.3))
    }

    private static func themedRGB(_ light: UInt32, _ dark: UInt32) -> ThemedRGB {
        ThemedRGB(light: RGB(light), dark: RGB(dark))
    }

    private static func themed(_ light: UInt32, _ dark: UInt32) -> Color {
        Color(themedRGB(light, dark))
    }
}

extension View {
    /// A solid surface behind a control or a strip over the chat (the
    /// Telegram-style look: no glass), with a hairline of its own.
    func chrome<S: Shape>(_ shape: S) -> some View {
        background(TalkTheme.bar, in: shape)
            .overlay(shape.stroke(TalkTheme.hair, lineWidth: 0.5))
    }
}
