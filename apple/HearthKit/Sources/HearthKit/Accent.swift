// Colours: Hearth's design tokens and the accent derived from the
// account's primary colour, as plain values the views turn into colours.

import Foundation
import HearthCore
import HearthDesign

/// A colour as red, green and blue from 0 to 1.
public struct RGB: Equatable, Sendable {
    public let red: Double
    public let green: Double
    public let blue: Double

    /// From a token (`0xRRGGBB`, design/tokens.json).
    public init(_ value: UInt32) {
        red = Double((value >> 16) & 0xff) / 255
        green = Double((value >> 8) & 0xff) / 255
        blue = Double(value & 0xff) / 255
    }

    /// Reads `#rrggbb`, the form of the core's palette.
    public init?(hex: String) {
        let digits = hex.hasPrefix("#") ? hex.dropFirst() : Substring(hex)
        guard digits.count == 6, let value = UInt32(digits, radix: 16) else { return nil }
        self.init(value)
    }
}

/// One colour in the light and the dark theme.
public struct ThemedRGB: Equatable, Sendable {
    public let light: RGB
    public let dark: RGB

    public init(light: RGB, dark: RGB) {
        self.light = light
        self.dark = dark
    }

    init(light: UInt32, dark: UInt32) {
        self.init(light: RGB(light), dark: RGB(dark))
    }
}

/// The colours of the app's frame: the accent from the account's primary
/// (the core's palette_of, the web's derivation), used for selection,
/// primary buttons and small marks only; the rest are the tokens'
/// neutral, solid surfaces.
public struct HearthColours: Equatable, Sendable {
    public let accent: ThemedRGB
    public let surface = ThemedRGB(light: Tokens.Light.surface, dark: Tokens.Dark.surface)
    /// A pressed row.
    public let surface3 = ThemedRGB(light: Tokens.Light.surface3, dark: Tokens.Dark.surface3)
    public let pageBackground = ThemedRGB(light: Tokens.Light.pageBg, dark: Tokens.Dark.pageBg)
    public let border = ThemedRGB(light: Tokens.Light.borderDark, dark: Tokens.Dark.borderDark)
    public let text = ThemedRGB(light: Tokens.Light.text, dark: Tokens.Dark.text)
    public let muted = ThemedRGB(light: Tokens.Light.muted, dark: Tokens.Dark.muted)
    public let danger = ThemedRGB(light: Tokens.Light.danger, dark: Tokens.Dark.danger)
    public let favourite = ThemedRGB(light: Tokens.Light.favourite, dark: Tokens.Dark.favourite)

    /// For an account's primary colour (`#rrggbb`; the core gives Hearth's
    /// default palette for anything else, so signed out uses that too).
    public init(primary: String) {
        let p = paletteOf(primary: primary)
        // The core writes every member as #rrggbb.
        accent = ThemedRGB(light: RGB(hex: p.accent)!, dark: RGB(hex: p.darkAccent)!)
    }
}
