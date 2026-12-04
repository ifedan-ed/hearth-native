// Hearth Desktop's scene in the Mac app: the menu bar item with its panel
// (a MenuBarExtra in its window style), inserted only when this build
// carries the sync service (SyncHost.make). The sync window (sign-in, needs
// attention, conflicts) is SyncHost's own NSWindow, not a scene: a Window
// scene closed with dismissWindow never came back for openWindow from the
// panel (GitHub runs 47347325850 and 47414514389), and a menu bar app's
// one window is plainest kept by the app itself.

#if os(macOS)
import DesktopKit
import SwiftUI

struct SyncScenes: Scene {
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
    }
}

/// The sync window's content: what its route names (SyncHost.showWindow).
struct SyncWindow: View {
    let host: SyncHost

    var body: some View {
        Group {
            switch host.route {
            case .signIn:
                if let signIn = host.signIn {
                    SyncSignInView(signIn: signIn) { host.closeWindow() }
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
        .tint(SyncTint.accent)
        .onAppear(perform: LaunchSettings.applyTestAppearance)
    }
}
#endif
