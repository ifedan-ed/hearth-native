// Hearth Talk's colours (docs/design.md, Hearth Talk): the chat's plain
// ground and its bubbles, the badges, the initials' tones, the glass of
// the floating buttons. The accent is the account's (HearthColours), and
// one's own bubble is a tint of it, so an organisation's colour repaints
// the chat; everything else is written here once and read by every Talk
// view.

import HearthKit
import SwiftUI

enum TalkTheme {
    /// The chat's ground: plain, one quiet step off the bubbles' surface
    /// (the fill token in light, the page in dark).
    static let ground = themed(0xf5f5f5, 0x141414)

    /// One's own bubble: the accent, mostly white in light and nearly
    /// half black in dark, so the text on it is the page's own text.
    static func own(_ accent: Color, _ scheme: ColorScheme) -> Color {
        scheme == .dark ? accent.mix(with: .black, by: 0.45) : accent.mix(with: .white, by: 0.82)
    }
    static let ownText = themed(0x242424, 0xffffff)
    static let ownMeta = Color(themedRGB(0x242424, 0xffffff)).opacity(0.58)
    /// What marks something inside one's own bubble (a quote's bar and
    /// name, read ticks, a played bar): the accent on the light tint,
    /// white on the dark one, where the accent would not read.
    static func ownMark(_ accent: Color, _ scheme: ColorScheme) -> Color {
        scheme == .dark ? .white : accent
    }
    /// The others' bubbles: the surface.
    static let other = themed(0xffffff, 0x292929)
    static let otherText = themed(0x242424, 0xffffff)
    static let otherMeta = Color(themedRGB(0x242424, 0xffffff)).opacity(0.5)
    /// A quote, a card or code inside a bubble: a wash of the text's colour.
    static let quoteOwn = Color(themedRGB(0x000000, 0xffffff)).opacity(0.07)
    static let quoteOther = Color(themedRGB(0x000000, 0xffffff)).opacity(0.06)
    /// A hairline inside a bubble (a rule, a table's lines).
    static let line = Color(themedRGB(0x000000, 0xffffff)).opacity(0.16)
    /// A day's pill on the ground, and its words.
    static let dayFill = Color(themedRGB(0x000000, 0xffffff)).opacity(0.07)
    /// A voice note's bars, not yet played.
    static let waveOther = themed(0xb4bcc6, 0x5d6470)
    static let waveOwn = Color(themedRGB(0x242424, 0xffffff)).opacity(0.3)
    /// The reaction chip and the ring of ground around it.
    static let reaction = themed(0xffffff, 0x2a2b2f)
    static let reactionRing = themed(0xf5f5f5, 0x141414)
    /// The day's name in its pill.
    static let day = Color(themedRGB(0x3c3c43, 0xebebf5)).opacity(0.75)
    /// A muted chat's badge.
    static let mutedBadge = themed(0xaeaeb2, 0x636366)
    /// The wash under the chat's floating top: the ground at 92%.
    static let edge = Color(themedRGB(0xf5f5f5, 0x141414)).opacity(0.92)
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
    /// A Liquid Glass circle or capsule behind a floating control (the
    /// iPhone's buttons over the content in direction B).
    func glass<S: Shape>(_ shape: S) -> some View {
        glassEffect(.regular.interactive(), in: shape)
    }
}
