// Making the core and the app model once per process (the settings are
// Shared/LaunchSettings.swift's, shared with the extensions).

import Foundation
import HearthCore
import HearthKit
import os
#if os(macOS)
import AppKit
#endif

/// The app's start: the core and the app model, or why there is none.
enum Startup {
    case ready(AppModel)
    /// No server typed yet: the app asks for one (ServerView).
    case server
    case failed(String)

    @MainActor
    static func start() -> Startup {
        // First, so the cold start's own part is measured from here.
        let log = Logger(subsystem: "com.danvics.hearth", category: "budget")
        let budgets = Budgets(sinceProcessStart: ProcessClock.sinceStart) { measurement in
            log.notice("\(measurement.line, privacy: .public)")
        }
        LaunchSettings.keepServerOfEarlierInstall()
        do {
            let began = ContinuousClock.now
            let settings = try LaunchSettings.read()
            // The system's Files app hears of every folder that changed.
            let events = CoreEvents(onFolderChanged: { _ in FilesDomain.changed() })
            let core = try settings.makeCore(observer: events)
            // Only on Wi-Fi: the core hears whether the network is metered.
            Metered.watch(core)
            let made = ContinuousClock.now
            guard let origin = URL(string: settings.origin) else { throw LaunchSettings.Failure.badOrigin(settings.origin) }
            let app = AppModel(core: core, events: events.stream, budgets: budgets, links: LinkRouter(origin: origin),
                               store: DefaultsSettings.make())
            // The in-app updater (ad hoc builds): its install link opens
            // in the system, which asks the person.
            if let updater = try settings.makeUpdater(core: core) {
                app.updates = UpdateModel(updater: updater) { url in await SystemLinks.open(url) }
            }
            let runner = TransferRunner(core: core, group: settings.appGroup)
            TransferRunner.shared = runner
            app.sessionChanged = { signedIn in
                // The name Hearth Talk's sign-in offers ("Continue as"),
                // never a token; gone at sign-out.
                GroupStore.set(AppHandoff.nameKey, signedIn ? app.account?.displayName : nil)
                if signedIn {
                    FilesDomain.signedIn()
                    runner.foreground()
                } else {
                    FilesDomain.signedOut()
                    runner.stop()
                }
            }
            // A wiped device: the app deletes its own data (DeviceWipe).
            app.wipe = { DeviceWipe.run() }
            if let account = app.account {
                FilesDomain.signedIn()
                GroupStore.set(AppHandoff.nameKey, account.displayName)
            }
            let resumed = ContinuousClock.now
            // Where the start's own time goes (settings and the core; the
            // kept session and the cache opened).
            log.notice("budget start core-ms=\(BudgetMeasurement.ms(made - began), privacy: .public) resume-ms=\(BudgetMeasurement.ms(resumed - made), privacy: .public)")
            return .ready(app)
        } catch LaunchSettings.Failure.noServer {
            return .server
        } catch {
            return .failed(CoreErrors.message(error))
        }
    }
}

