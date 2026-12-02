// Direction B's colours (docs/design.md, Hearth Talk): the chat's ground
// and bubbles, the badges, the initials' tones, the glass of the floating
// buttons. The accent is the account's (HearthColours); everything else is
// written here once and read by every Talk view.

import HearthKit
import SwiftUI

enum TalkTheme {
    /// The chat's ground: a soft vertical wash.
    static let ground = LinearGradient(stops: [
        .init(color: themed(0xf3f8fd, 0x060b11), location: 0),
        .init(color: themed(0xffffff, 0x000000), location: 0.43),
        .init(color: themed(0xeef5fc, 0x06101a), location: 1),
    ], startPoint: .top, endPoint: .bottom)

    /// One's own bubble (light: #2a8ad7 to #0f6cbd; dark: #2e99d3 to #1270bb).
    static let own = LinearGradient(colors: [themed(0x2a8ad7, 0x2e99d3), themed(0x0f6cbd, 0x1270bb)],
                                    startPoint: .top, endPoint: .bottom)
    static let ownText = Color.white
    static let ownMeta = Color.white.opacity(0.72)
    /// The others' bubbles.
    static let other = themed(0xeceef1, 0x222326)
    static let otherText = themed(0x0a0a0a, 0xffffff)
    static let otherMeta = Color(themedRGB(0x0a0a0a, 0xffffff)).opacity(0.44)
    /// A quote inside a bubble.
    static let quoteOwn = Color.white.opacity(0.18)
    static let quoteOther = Color(themedRGB(0x000000, 0xffffff)).opacity(0.06)
    /// A voice note's bars, not yet played.
    static let waveOther = themed(0xb4bcc6, 0x5d6470)
    static let waveOwn = Color.white.opacity(0.45)
    /// The reaction chip and the ring of ground around it.
    static let reaction = themed(0xffffff, 0x2a2b2f)
    static let reactionRing = themed(0xf2f7fc, 0x03070c)
    /// The day's name.
    static let day = Color(themedRGB(0x3c3c43, 0xebebf5)).opacity(0.6)
    /// A muted chat's badge.
    static let mutedBadge = themed(0xaeaeb2, 0x636366)
    /// The list's page.
    static let page = themed(0xffffff, 0x000000)
    /// The attach sheet's round buttons: the accent at 10% (20% in dark).
    static func tint(_ accent: Color) -> some ShapeStyle { accent.opacity(0.12) }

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
