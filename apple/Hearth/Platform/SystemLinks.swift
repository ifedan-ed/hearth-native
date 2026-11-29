// A link handed to the system (the in-app updater's itms-services link:
// iOS shows its own install prompt).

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
