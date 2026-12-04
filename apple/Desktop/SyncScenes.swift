// Hearth Desktop's scenes in the Mac app: the menu bar item with its panel
// (a MenuBarExtra in its window style) and the sync window (sign-in, needs
// attention, conflicts). Inserted only when this build carries the sync
// service (SyncHost.make).

#if os(macOS)
import DesktopKit
import SwiftUI

struct SyncScenes: Scene {
    static let windowID = "sync"
    let host: SyncHost?

    var body: some Scene {
        MenuBarExtra(isInserted: .constant(host != nil)) {
            if let host, let model = host.model {
                SyncPanel(host: host, model: model)
            } else {
                ProgressView().padding(24)
            }
        } label: {
            SyncMenuBarLabel(view: host?.model?.overall ?? SyncTrayView(state: .signedOut, label: "Signed out"))
        }
        .menuBarExtraStyle(.window)

        Window("Hearth Sync", id: Self.windowID) {
            if let host {
                SyncWindow(host: host)
            }
        }
        .windowResizability(.contentSize)
        .defaultLaunchBehavior(.suppressed)
        .restorationBehavior(.disabled)
    }
}

/// The sync window: what its route names.
struct SyncWindow: View {
    let host: SyncHost
    @Environment(\.dismissWindow) private var dismissWindow

    var body: some View {
        Group {
            switch host.route {
            case .signIn:
                if let signIn = host.signIn {
                    SyncSignInView(signIn: signIn) { dismissWindow(id: SyncScenes.windowID) }
                }
            case .attention:
                if let model = host.model {
                    SyncAttentionPage(model: model).frame(width: 480, height: 460)
                }
            case .conflicts:
                if let model = host.model {
                    SyncConflictsPage(host: host, model: model).frame(width: 560, height: 460)
                }
            }
        }
        .modifier(SyncTextSize())
        .tint(SyncTint.accent)
        .navigationTitle(title)
        .onAppear(perform: LaunchSettings.applyTestAppearance)
    }

    private var title: String {
        switch host.route {
        case .signIn: "Hearth Sync"
        case .attention: "Needs Attention"
        case .conflicts: "Conflicts"
        }
    }
}
#endif
