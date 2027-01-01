// Hearth Desktop for the Mac (docs/plans/desktop.md): the menu bar item
// with its panel (a MenuBarExtra in its window style) and Settings. The
// sync window (sign-in, needs attention, conflicts) is SyncHost's own
// NSWindow, not a scene: a Window scene closed with dismissWindow never
// came back for openWindow from the panel (GitHub runs 47347325850 and
// 47414514389), and a menu bar app's one window is plainest kept by the
// app itself.

import DesktopKit
import SwiftUI

@main
struct DesktopApp: App {
    @State private var host = SyncHost()

    var body: some Scene {
        MenuBarExtra {
            if let model = host.model {
                SyncPanel(host: host, model: model)
            } else {
                ProgressView().padding(24)
            }
        } label: {
            SyncMenuBarLabel(view: host.model?.overall ?? SyncTrayView(state: .signedOut, label: "Signed out"))
        }
        .menuBarExtraStyle(.window)

        Settings {
            SyncSettingsView(host: host)
        }
    }
}

/// The sync window's content: what its route names (SyncHost.showWindow).
struct SyncWindow: View {
    let host: SyncHost

    var body: some View {
        switch host.route {
        case .signIn:
            if let signIn = host.signIn {
                SyncSignInView(signIn: signIn) { host.closeWindow() }
            }
        case .attention:
            if let model = host.model {
                SyncAttentionPage(model: model) { host.showSignIn(again: $0) }
                    .frame(width: 480, height: 460)
            }
        case .conflicts:
            if let model = host.model {
                SyncConflictsPage(host: host, model: model).frame(width: 560, height: 460)
            }
        }
    }
}
