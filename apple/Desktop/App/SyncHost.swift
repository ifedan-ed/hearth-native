// The app's one object: the desktop's state folder and the service's
// program, the sync window, and the system's pieces the sync screens use
// (Finder, the browser, login items, notifications). Its models
// (DesktopKit) hold the logic; this holds what only a Mac has.

import AppKit
import DesktopKit
import Observation
import SwiftUI
import UserNotifications

@MainActor
@Observable
final class SyncHost {
    /// What the sync window shows.
    enum Route: Equatable {
        case signIn
        case attention
        case conflicts
    }

    /// Nil until the state folder is read (off the main actor), then the
    /// models over it.
    private(set) var model: SyncModel?
    private(set) var settings: SyncSettingsModel?
    /// The sign-in in progress, when the window shows one.
    private(set) var signIn: SyncSignInModel?
    var route: Route = .signIn
    /// The panel is open: the services are asked more often.
    @ObservationIgnored var panelOpen = false

    /// Whether the services are the LaunchAgent's (not a test's stand-in).
    @ObservationIgnored private let ownAgent = TestSettings.syncProgram == nil

    init() {
        Task { await run() }
    }

    /// Reads the accounts off the main actor, starts the services that are
    /// not running, then keeps asking them while the app runs.
    private func run() async {
        TestSettings.applyAppearance()
        let ownAgent = ownAgent
        if ownAgent && SyncAgent.placePasses {
            let alert = NSAlert()
            alert.messageText = "Move Hearth Desktop to Applications first"
            alert.addButton(withTitle: "Quit")
            NSApp.activate()
            alert.runModal()
            NSApp.terminate(nil)
            return
        }
        let (config, program, reset) = (SyncPlaces.state.path, TestSettings.syncProgram ?? SyncAgent.program, TestSettings.reset)
        let made: Result<SyncDesktop, any Error> = await Task.detached(priority: .userInitiated) { () -> Result<SyncDesktop, any Error> in
            Result { () throws -> SyncDesktop in
                if reset {
                    // Every service stopped and its device disconnected,
                    // then the state folder emptied.
                    let old = try SyncDesktop(configDir: config, serviceProgram: program)
                    for a in old.accounts() { try? old.signOut(id: a.id) }
                    try? FileManager.default.removeItem(atPath: config)
                }
                return try SyncDesktop(configDir: config, serviceProgram: program)
            }
        }.value
        let desktop: SyncDesktop
        switch made {
        case .success(let d): desktop = d
        case .failure(let error):
            NSAlert(error: error).runModal()
            NSApp.terminate(nil)
            return
        }
        let model = SyncModel(desktop: desktop)
        model.notify = { [weak self] in self?.post($0) }
        let settings = SyncSettingsModel(desktop: desktop, login: Self.loginItem)
        self.model = model
        self.settings = settings
        await settings.load()
        await model.refresh()
        // Quit ends a sign-in under way, and syncing, which starts again with
        // the app.
        NotificationCenter.default.addObserver(forName: NSApplication.willTerminateNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.signIn?.cancelNow()
                if ownAgent { SyncAgent.stop() }
            }
        }
        if ownAgent {
            await registerAgent()
            await model.startStopped()
            // A first start: the menu bar item alone would go unseen.
            if model.accounts.isEmpty { showSignIn() }
        } else {
            await model.startStopped()
        }
        await model.watch(every: { [weak self] in self?.panelOpen == true ? .seconds(1) : .seconds(3) },
                          keepStarted: { ownAgent && !SyncAgent.turnedOff })
    }

    // MARK: The services

    private func registerAgent(anew: Bool = false) async {
        do { try await SyncAgent.register(anew: anew) } catch { NSLog("the sync agent was not registered: %@", "\(error)") }
    }

    /// Start, on an account that is not running: System Settings where the
    /// person turned the agent off, else the agent registered anew (an app
    /// replaced by another build of the same number) and started.
    func start(_ account: SyncAccount) async {
        if ownAgent {
            if SyncAgent.turnedOff { return SyncAgent.openSystemSettings() }
            await registerAgent(anew: true)
        }
        await model?.start(account.id)
    }

    // MARK: The sync window

    /// The one sync window, made on first use and kept (closing hides it).
    @ObservationIgnored private var window: NSWindow?

    /// Shows the sync window at `route`, above the others.
    func showWindow(_ route: Route) {
        self.route = route
        let window = self.window ?? makeWindow()
        window.title = Self.title(of: route)
        if !window.isVisible, let page = window.contentView {
            // Centred at the page's size, which the window would else take
            // only after, growing off the screen.
            page.layoutSubtreeIfNeeded()
            window.setContentSize(page.fittingSize)
            window.center()
        }
        NSApp.activate()
        window.makeKeyAndOrderFront(nil)
        // At a start the system may leave another app active; the window is
        // put above that app's windows all the same.
        window.orderFrontRegardless()
    }

    /// Closes the sync window (a finished sign-in).
    func closeWindow() {
        window?.close()
    }

    /// The window over SwiftUI's SyncWindow, sized by its content as each
    /// route's page asks; not released on close, so it opens again. Closing
    /// it ends a sign-in under way.
    private func makeWindow() -> NSWindow {
        let controller = NSHostingController(rootView: SyncWindow(host: self))
        controller.sizingOptions = .preferredContentSize
        let window = NSWindow(contentViewController: controller)
        window.styleMask = [.titled, .closable, .miniaturizable]
        window.isReleasedWhenClosed = false
        window.identifier = NSUserInterfaceItemIdentifier("sync")
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: window, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.signIn?.cancel() }
        }
        self.window = window
        return window
    }

    private static func title(of route: Route) -> String {
        switch route {
        case .signIn: "Hearth Desktop"
        case .attention: "Needs Attention"
        case .conflicts: "Conflicts"
        }
    }

    // MARK: Sign-in

    /// Starts a new sign-in in the sync window (Sign In, Add Account, a
    /// stop that needs signing in again: that account's server and folder).
    func showSignIn(again account: SyncAccount? = nil) {
        guard let model else { return }
        signIn?.cancel()
        signIn = SyncSignInModel(
            desktop: model.desktop,
            server: (account?.server ?? model.desktop.lastServer()).map(SyncPaths.server) ?? "",
            folder: account?.folder ?? SyncPaths.defaultFolder(home: NSHomeDirectory(), taken: model.desktop.accounts().map(\.folder)),
            deviceName: Host.current().localizedName ?? "Mac",
            openPage: Self.openPage,
            connected: { [weak self] _ in Task { await self?.signedIn() } })
        showWindow(.signIn)
    }

    private func signedIn() async {
        await model?.refresh()
        if settings?.startAtLogin == true { await settings?.setStartAtLogin(true) }
    }

    /// Hearth's page in the system browser.
    private static func openPage(_ url: URL) {
        switch TestSettings.browser {
        case nil: NSWorkspace.shared.open(url)
        case "-": break
        case let program?:
            _ = try? Process.run(URL(filePath: program), arguments: [url.absoluteString])
        }
    }

    // MARK: Finder and the browser

    func open(_ url: URL) {
        NSWorkspace.shared.open(url)
    }

    func showInFinder(_ urls: [URL]) {
        NSWorkspace.shared.activateFileViewerSelecting(urls)
    }

    func openFolder(_ account: SyncAccount) {
        NSWorkspace.shared.open(URL(fileURLWithPath: account.folder, isDirectory: true))
    }

    /// Hearth in the browser (the account's server).
    func openHearth(_ account: SyncAccount) {
        if let url = URL(string: account.server) { NSWorkspace.shared.open(url) }
    }

    /// The conflict copies' file moves, with the system's Trash.
    let conflictFiles = SyncConflictFiles { try FileManager.default.trashItem(at: $0, resultingItemURL: nil) }

    // MARK: Notifications

    private func post(_ notice: SyncNotice) {
        guard settings?.notifications == true else { return }
        let content = UNMutableNotificationContent()
        switch notice {
        case .attention(let label): content.title = label
        case .conflict(let name):
            content.title = "Conflict"
            content.body = name
        }
        let center = UNUserNotificationCenter.current()
        Task {
            guard (try? await center.requestAuthorization(options: [.alert])) == true else { return }
            try? await center.add(UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil))
        }
    }

    /// Start at login: the app as the system's login item. Test builds
    /// never change the test machine's.
    private static var loginItem: any LoginItem {
        #if HEARTH_TEST_SEAMS
        TestLoginItem()
        #else
        AppLoginItem()
        #endif
    }
}

#if HEARTH_TEST_SEAMS
private struct TestLoginItem: LoginItem {
    func set(_ on: Bool) throws {
        UserDefaults.standard.set(on, forKey: "test.loginItem")
    }
}
#endif
