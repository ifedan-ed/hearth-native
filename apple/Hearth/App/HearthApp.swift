// The app: one window over the app model; on the Mac, Settings too.

import HearthKit
import SwiftUI

@main
struct HearthApp: App {
    #if os(iOS)
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    #endif
    @State private var startup = Startup.start()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            switch startup {
            case .ready(let app):
                RootView().environment(app)
                    // Another server chosen at sign-in: the app starts
                    // again over it (a new core, its own data folder).
                    .environment(\.restart, Restart { startup = Startup.start() })
                    .onAppear(perform: LaunchSettings.applyTestAppearance)
                    // A link goes to the open window (on the Mac a window
                    // group would otherwise open a new window for each).
                    .handlesExternalEvents(preferring: ["*"], allowing: ["*"])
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
                        // A book opened at start (the Library's budgets).
                        if let id = LaunchSettings.testBook { await BookOpener.openBook(fileId: id, title: "", app: app) }
                    }
                    // The updater asks at start, at a sign-in and whenever
                    // the app comes to the front (the core asks Hearth at
                    // most once a day); only signed in, as Hearth answers.
                    .task(id: UpdateMoment(active: phase == .active, account: app.account?.userId)) {
                        if phase == .active, app.account != nil { await app.updates?.check() }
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
            if case .ready(let app) = startup {
                MacSettingsView().environment(app)
            }
        }
        #endif
    }
}

/// When the updater asks again: the app in front, and who is signed in.
private struct UpdateMoment: Equatable {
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
