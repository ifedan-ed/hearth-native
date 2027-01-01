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
    /// The floor (HEARTH_TEST_FLOOR, test builds): an empty window, no
    /// core; its first appearance is logged against the process's start.
    case floor(Budgets)

    @MainActor
    static func start() -> Startup {
        // First, so the cold start's own part is measured from here.
        let log = Logger(subsystem: "com.danvics.hearth", category: "budget")
        let budgets = Budgets(sinceProcessStart: ProcessClock.sinceStart) { measurement in
            log.notice("\(measurement.line, privacy: .public)")
        }
        if LaunchSettings.testFloor { return .floor(budgets) }
        // The session ended while only the File Provider extension ran:
        // what only the app can remove goes now (DeviceWipe).
        DeviceWipe.afterExtension()
        LaunchSettings.keepServerOfEarlierInstall()
        do {
            let began = ContinuousClock.now
            let settings = try LaunchSettings.read()
            // The system's Files app hears of every folder that changed.
            let events = CoreEvents(
                onFolderChanged: { _ in FilesDomain.changed() },
                onNotice: { Diagnostics.record("app", "transfers", detail: $0, note: true) }
            )
            let core = try settings.makeCore(observer: events)
            // Only on Wi-Fi: the core hears whether the network is metered.
            Metered.watch(core)
            let made = ContinuousClock.now
            guard let origin = URL(string: settings.origin) else { throw LaunchSettings.Failure.badOrigin(settings.origin) }
            let app = AppModel(core: core, events: events.stream, budgets: budgets, links: LinkRouter(origin: origin),
                               store: DefaultsSettings.make())
            // The Copilot's button reads whether the account has it here.
            CopilotPresence.shared.app = app
            let runner = TransferRunner(core: core, group: settings.appGroup)
            TransferRunner.shared = runner
            app.transferStopped = { runner.withdraw() }
            // The system's search and quick actions (Spotlight's index of
            // the recent and favourite files, the App Intents' way in).
            // Nothing is indexed here: the first pass comes after the
            // first frame, once the lists have settled.
            let search = SystemSearch(app: app, core: core)
            SystemSearch.shared = search
            #if os(iOS)
            // The newest file in the menu of the icon held on the Home
            // Screen; none is left there from a session that ended while
            // the app was closed.
            let menu = HomeMenuFollower(core: core) { HomeScreenMenu.set($0) }
            // The newest files in the widget, likewise.
            let glance = GlanceFollower(core: core) { WidgetFiles.set($0) }
            if app.account == nil {
                menu.clear()
                glance.clear()
            }
            app.filesChanged = {
                search.filesChanged()
                menu.changed()
                glance.changed()
            }
            #else
            app.filesChanged = { search.filesChanged() }
            #endif
            app.sessionChanged = { signedIn in
                if signedIn {
                    FilesDomain.signedIn()
                    runner.foreground()
                } else {
                    FilesDomain.signedOut()
                    DeviceWipe.forgetFilesRequests()
                    DeviceWipe.forgetShown()
                    runner.stop()
                    AppDataWipe.caches()
                    search.clear()
                    #if os(iOS)
                    menu.clear()
                    glance.clear()
                    #endif
                    // The extension heard of a wipe before the app heard
                    // of the session's end: the wipe is run here.
                    if SessionEndMark.take() == .wiped { DeviceWipe.run() }
                }
            }
            // A wiped device: the app deletes its own data (DeviceWipe);
            // the extension's mark of the same end is spent.
            app.wipe = {
                _ = SessionEndMark.take()
                DeviceWipe.run()
            }
            // The bell's side of the system: the icon's badge and the
            // notifications the phone shows; Hearth's silent push has
            // the bell read its list.
            app.bellSystem = PhoneBell()
            #if os(iOS)
            HearthPush.refreshBell = { [weak app] in await app?.bell?.refresh() ?? false }
            HearthPush.dismissed = { [weak app] id in await app?.bell?.dismissed(id) }
            // A tapped notification's place, as from the app's bell; what
            // is not this app's (/meet/, /mail) is the system's to open.
            HearthPush.taps.follow = { [weak app] link in
                guard let app, let url = app.links.webAddress(link) else { return }
                if !app.open(url, fromApp: true) { Task { _ = await SystemLinks.open(url) } }
            }
            #endif
            #if os(iOS)
            // An item picked in the Home Screen's menu.
            HomeScreenMenu.picked.follow = { [weak app] item in
                if let route = HomeMenu.route(item) { app?.follow(route) }
            }
            #endif
            // Notes in Spotlight.
            app.notesIndexer = NoteSpotlight()
            if app.account != nil { FilesDomain.signedIn() }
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

