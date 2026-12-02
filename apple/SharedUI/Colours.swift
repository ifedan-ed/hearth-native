// HearthKit's colours as SwiftUI colours that follow light and dark.

import HearthKit
import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif

extension Color {
    init(_ rgb: RGB) {
        self.init(.sRGB, red: rgb.red, green: rgb.green, blue: rgb.blue)
    }

    /// One colour for light, another for dark, switched by the system.
    init(_ themed: ThemedRGB) {
        #if os(iOS)
        self.init(uiColor: UIColor { traits in
            UIColor(Color(traits.userInterfaceStyle == .dark ? themed.dark : themed.light))
        })
        #else
        self.init(nsColor: NSColor(name: nil) { appearance in
            NSColor(Color(appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? themed.dark : themed.light))
        })
        #endif
    }
}

extension EnvironmentValues {
    /// The frame's colours: the account's accent and the tokens' neutrals.
    @Entry var colours = HearthColours(primary: "")
}
