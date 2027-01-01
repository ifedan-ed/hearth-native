// A link handed to the system (Hearth Talk's: it says whether an app took it).

import Foundation
#if os(iOS)
import UIKit
#else
import AppKit
#endif

@MainActor
enum SystemLinks {
    /// Opens `url` with whatever the system has for it; whether it took it.
    static func open(_ url: URL) async -> Bool {
        #if os(iOS)
        await UIApplication.shared.open(url)
        #else
        NSWorkspace.shared.open(url)
        #endif
    }
}
