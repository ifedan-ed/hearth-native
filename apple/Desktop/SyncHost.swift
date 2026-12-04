// Hearth Desktop on the Mac (docs/plans/desktop.md): the sync service's
// program, the desktop's state folder, and the OS's pieces the sync screens
// use (Finder, the browser, login items, notifications). Its models
// (DesktopKit) hold the logic; this holds what only a Mac has.
//
// The service's program is one setting: the `hearth-sync` inside the app
// bundle (Contents/MacOS/hearth-sync; the LaunchAgent through SMAppService
// later starts the same file). A build that carries none has no sync and no
// menu bar icon: today's releases, until the engine ships. Test builds
// alone (HEARTH_TEST_SEAMS) read the UI tests' settings:
//   HEARTH_TEST_SYNC_PROGRAM=PATH the program instead (the stand-in,
//                        hearth-sync-standin, whose scene the UI tests set
//                        with HEARTH_STANDIN_SCENE and HEARTH_STANDIN_GRANT
//                        in the app's environment, which the service gets)
//   HEARTH_TEST_RESET=1  every account signed out, the state folder
//                        emptied and the last server forgotten at start
//   HEARTH_TEST_NO_BROWSER=1 the grant's page is not opened in the
//                        system browser (the UI tests drive the app only)

#if os(macOS)
import AppKit
import DesktopKit
import Observation
import ServiceManagement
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
    var panelOpen = false
    /// The Settings scene's tab (Sync when opened from the panel).
    var settingsTab: SettingsTab = .hearth

    enum SettingsTab: Hashable {
        case hearth
        case sync
    }

    @ObservationIgnored private let program: String
    @ObservationIgnored private let config: URL

    /// The host when this build carries the service, already starting
    /// (`run`, for the app's life); nil otherwise.
    static func make() -> SyncHost? {
        guard let program = servicePath else { return nil }
        let host = SyncHost(program: program)
        Task { await host.run() }
        return host
    }

    private init(program: String) {
        self.program = program
        // The app's own folder for the desktop's state (accounts.json,
        // settings.json, each service's home and its control socket).
        config = URL.applicationSupportDirectory.appending(path: "Hearth Sync", directoryHint: .isDirectory)
    }

    /// Reads the accounts off the main actor, starts the services that are
    /// not running, then keeps asking them while the app runs.
    private func run() async {
        // The UI tests' dark look reaches the panel too, which opens before
        // any window that would apply it.
        LaunchSettings.applyTestAppearance()
        let (config, program, reset) = (config.path, program, Self.testReset)
        if reset {
            // The test's start is a first start: no server offered again.
            UserDefaults.standard.removeObject(forKey: Self.lastServerKey)
        }
        let made: Result<SyncDesktop, any Error> = await Task.detached(priority: .userInitiated) {
            Result {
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
        guard case .success(let desktop) = made else {
            if case .failure(let error) = made { Self.log("sync: the state folder cannot be read: \(error)") }
            return
        }
        let model = SyncModel(desktop: desktop)
        model.notify = { [weak self] in self?.post($0) }
        let settings = SyncSettingsModel(desktop: desktop, login: Self.loginItem)
        self.model = model
        self.settings = settings
        await settings.load()
        await model.refresh()
        await model.startStopped()
        await model.watch { [weak self] in self?.panelOpen == true ? .seconds(1) : .seconds(3) }
    }

    // MARK: The sync window

    /// The one sync window, made on first use and kept (closing hides it).
    @ObservationIgnored private var window: NSWindow?

    /// Shows the sync window at `route`, in front, the app active.
    func showWindow(_ route: Route) {
        self.route = route
        let window = self.window ?? makeWindow()
        window.title = Self.title(of: route)
        if !window.isVisible { window.center() }
        NSApp.activate()
        window.makeKeyAndOrderFront(nil)
    }

    /// Closes the sync window (a finished sign-in).
    func closeWindow() {
        window?.close()
    }

    /// The window over SwiftUI's SyncWindow, sized by its content as each
    /// route's page asks; not released on close, so it opens again.
    private func makeWindow() -> NSWindow {
        let controller = NSHostingController(rootView: SyncWindow(host: self))
        controller.sizingOptions = .preferredContentSize
        let window = NSWindow(contentViewController: controller)
        window.styleMask = [.titled, .closable, .miniaturizable]
        window.isReleasedWhenClosed = false
        window.identifier = NSUserInterfaceItemIdentifier("sync")
        self.window = window
        return window
    }

    private static func title(of route: Route) -> String {
        switch route {
        case .signIn: "Hearth Sync"
        case .attention: "Needs Attention"
        case .conflicts: "Conflicts"
        }
    }

    // MARK: Sign-in

    /// Starts a new sign-in in the sync window (Sign In, Add Account, a
    /// stop that needs signing in again).
    func beginSignIn() {
        guard let model else { return }
        route = .signIn
        signIn = SyncSignInModel(
            desktop: model.desktop,
            server: UserDefaults.standard.string(forKey: Self.lastServerKey) ?? "",
            folder: SyncPaths.defaultFolder(home: Self.realHome),
            deviceName: Host.current().localizedName ?? "Mac",
            openPage: { url in if !Self.testNoBrowser { NSWorkspace.shared.open(url) } },
            connected: { [weak self] server in
                UserDefaults.standard.set(server, forKey: Self.lastServerKey)
                Task { await self?.signedIn() }
            })
    }

    private func signedIn() async {
        await model?.refresh()
        if settings?.startAtLogin == true { try? Self.loginItem.set(true) }
    }

    /// The server last signed in to, offered again in the Server field.
    private static let lastServerKey = "sync.lastServer"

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

    // MARK: Settings of this build

    private static var servicePath: String? {
        #if HEARTH_TEST_SEAMS
        if let path = ProcessInfo.processInfo.environment["HEARTH_TEST_SYNC_PROGRAM"] { return path }
        #endif
        return Bundle.main.url(forAuxiliaryExecutable: "hearth-sync")?.path
    }

    private static var testReset: Bool { LaunchSettings.testReset }

    private static var testNoBrowser: Bool {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_NO_BROWSER"] == "1"
        #else
        false
        #endif
    }

    /// The person's home folder: the synced folder is offered there. The
    /// Mac app runs outside the App Sandbox (Hearth-macOS.entitlements), so
    /// this is the real one, never a container's.
    static var realHome: String { NSHomeDirectory() }

    /// Start at login: the app as the system's login item. Test builds
    /// never change the test machine's login items; they keep the choice
    /// in their defaults instead.
    static var loginItem: any LoginItem {
        #if HEARTH_TEST_SEAMS
        TestLoginItem()
        #else
        MainAppLoginItem()
        #endif
    }

    private static func log(_ text: String) {
        NSLog("%@", text)
    }
}

/// The app itself as a login item (SMAppService.mainApp).
private struct MainAppLoginItem: LoginItem {
    func set(_ on: Bool) throws {
        if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
    }
}

#if HEARTH_TEST_SEAMS
private struct TestLoginItem: LoginItem {
    func set(_ on: Bool) throws {
        UserDefaults.standard.set(on, forKey: "sync.test.loginItem")
    }
}
#endif
#endif
