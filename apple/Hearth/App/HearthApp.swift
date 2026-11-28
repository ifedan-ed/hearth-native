// The app: one window over the app model; on the Mac, Settings too.

import HearthKit
import SwiftUI

@main
struct HearthApp: App {
    @State private var startup = Startup.start()

    var body: some Scene {
        WindowGroup {
            switch startup {
            case .ready(let app):
                RootView().environment(app)
                    .onAppear(perform: LaunchSettings.applyTestAppearance)
                    // A link goes to the open window (on the Mac a window
                    // group would otherwise open a new window for each).
                    .handlesExternalEvents(preferring: ["*"], allowing: ["*"])
            case .failed(let message): StartupFailedView(message: message)
            }
        }
        #if os(macOS)
        .defaultSize(width: 1040, height: 700)
        #endif

        #if os(macOS)
        Settings {
            if case .ready(let app) = startup {
                MacSettingsView().environment(app)
            }
        }
        #endif
    }
}

/// The settings or the device's storage cannot be read: a bug in the build.
struct StartupFailedView: View {
    let message: String

    var body: some View {
        ContentUnavailableView("Hearth cannot start", systemImage: "exclamationmark.triangle", description: Text(message))
    }
}
