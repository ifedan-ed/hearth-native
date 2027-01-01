// The app: one window over the app model; on the Mac, Settings too, and
// Hearth Desktop's menu bar item and sync window when the build carries the
// sync service (apple/Desktop, docs/plans/desktop.md).

import HearthKit
import SwiftUI

@main
struct HearthApp: App {
    #if os(iOS)
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    #endif
    @State private var startup = Startup.start()
    @Environment(\.scenePhase) private var phase
    #if os(macOS)
    /// Hearth Desktop: nil in a build without the sync service.
    @State private var sync = SyncHost.make()
    #endif

    var body: some Scene {
        WindowGroup {
            switch startup {
            case .ready(let app):
                RootView().environment(app)
                    // Another server chosen at sign-in: the app starts
                    // again over it (a new core, its own data folder).
                    .environment(\.restart, Restart {
                        // The old core's connection closes with it.
                        app.core.liveFront(front: false)
                        startup = Startup.start()
                    })
                    .onAppear(perform: LaunchSettings.applyTestAppearance)
                    // A link goes to the open window (on the Mac a window
                    // group would otherwise open a new window for each).
                    .handlesExternalEvents(preferring: ["*"], allowing: ["*"])
                    // The account's one live connection to Hearth: open
                    // while the app is not behind; each opening reads
                    // again what is on screen (the core's live.rs).
                    .onChange(of: phase, initial: true) { app.core.liveFront(front: phase != .background) }
                    // In front, the core sends the transfers; behind, the
                    // background session does.
                    .onChange(of: phase, initial: true) {
                        guard app.account != nil, let runner = TransferRunner.shared else { return }
                        switch phase {
                        case .active: runner.foreground()
                        case .background:
                            runner.background()
                            #if os(iOS)
                            TransferRunner.schedule()
                            #endif
                        default: break
                        }
                    }
                    .task { await TransferBudget.runIfAsked(app) }
                    // Test builds: a note opened at start (its budgets).
                    .task {
                        if let id = LaunchSettings.testOpenNote { NoteRequests.shared.ask(id == "list" ? .show : .open(id)) }
                    }
                    // Test builds: a PDF opened at start (its budgets).
                    .task { await PdfBudget.openIfAsked(app) }
                    // Hearth's notifications. In front and signed in, the
                    // bell is kept in step with Hearth (NotificationsModel:
                    // the list read at once, then live), which sets the
                    // icon's badge and withdraws what the phone shows of
                    // notifications read or gone; behind, it rests.
                    .task(id: BellMoment(active: phase == .active, account: app.account?.userId)) {
                        guard phase == .active else {
                            app.bell?.pause()
                            return
                        }
                        #if os(iOS)
                        // Hearth's own notifications: the token given to
                        // Hearth at every start, sign-in and return.
                        if app.account != nil {
                            HearthPush.start { token in
                                Task { try? await app.core.registerPush(token: token, apnsEnvironment: HearthPush.environment) }
                            }
                        } else {
                            HearthPush.stop()
                        }
                        #endif
                        if let bell = app.bell {
                            bell.resume()
                        } else if app.account == nil {
                            // Signed out: no number on the icon.
                            await PhoneBell().setBadge(0)
                        }
                    }
            case .server:
                ServerView(title: "Hearth", handoff: nil) { startup = Startup.start() }
            case .failed(let message): StartupFailedView(message: message)
            case .floor(let budgets):
                // As little as a window can show: what is above this in a
                // cold start is the app's own cost.
                Text("Hearth").onAppear { budgets.floorShown() }
            }
        }
        #if os(macOS)
        .defaultSize(width: 1040, height: 700)
        #endif

        #if os(macOS)
        Settings {
            MacSettingsTabs(startup: startup, sync: sync)
        }
        SyncScenes(host: sync)
        #endif
    }
}

#if os(macOS)
/// The Mac's Settings: Hearth's own settings (signed in), and Sync when the
/// build carries the sync service; the panel's Settings opens Sync.
private struct MacSettingsTabs: View {
    let startup: Startup
    let sync: SyncHost?

    var body: some View {
        if let sync {
            @Bindable var sync = sync
            TabView(selection: $sync.settingsTab) {
                Tab("Hearth", image: "ic_settings", value: SyncHost.SettingsTab.hearth) {
                    if case .ready = startup {
                        hearth
                    } else {
                        ContentUnavailableView("Signed out", systemImage: "person.crop.circle").frame(width: 460, height: 460)
                    }
                }
                Tab("Sync", image: "sync_up_to_date", value: SyncHost.SettingsTab.sync) {
                    SyncSettingsPane(host: sync)
                }
            }
            .onAppear(perform: LaunchSettings.applyTestAppearance)
        } else {
            hearth
        }
    }

    /// Hearth's own settings, as before the sync service: only signed in.
    @ViewBuilder private var hearth: some View {
        if case .ready(let app) = startup {
            MacSettingsView().environment(app)
        }
    }
}
#endif

/// When the bell is looked at again: the app in front, and who is signed in.
private struct BellMoment: Equatable {
    let active: Bool
    let account: Int64?
}

/// The settings or the device's storage cannot be read: a bug in the build.
struct StartupFailedView: View {
    let message: String

    var body: some View {
        ContentUnavailableView("Hearth cannot start", systemImage: "exclamationmark.triangle", description: Text(message))
    }
}
