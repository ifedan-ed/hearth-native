// Hearth's primary colour, read from the account's theming.

import Foundation

/// A colour as red, green and blue from 0 to 1: the account's primary
/// colour, which the app uses as its accent only (selection, primary
/// buttons, small marks), never as a surface.
public struct RGB: Equatable, Sendable {
    public let red: Double
    public let green: Double
    public let blue: Double

    /// Reads `#rrggbb` (the form Hearth's theming sends). `nil` for anything
    /// else, including an empty value: the app then keeps the system's tint.
    public init?(hex: String) {
        let digits = hex.hasPrefix("#") ? hex.dropFirst() : Substring(hex)
        guard digits.count == 6, let value = UInt32(digits, radix: 16) else { return nil }
        red = Double((value >> 16) & 0xff) / 255
        green = Double((value >> 8) & 0xff) / 255
        blue = Double(value & 0xff) / 255
    }
}
