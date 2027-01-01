// The sync services as the Mac runs them: one LaunchAgent in the app's
// bundle (SMAppService), whose program keeps every account's service going
// (Agent/main.swift). They run from the app's start until Quit, and go on
// if the app itself crashes.

import DesktopKit
import Foundation
@preconcurrency import ServiceManagement

@MainActor
enum SyncAgent {
    /// The program the shared code runs the service with.
    static let program = Bundle.main.bundleURL.appending(path: "Contents/MacOS/hearth-sync-agent").path

    /// The app launchd last took the agent from: its place and build.
    private static let takenKey = "agentTakenFrom"

    /// Whether the app runs from a place that goes away: its disk image, or
    /// the read-only copy macOS opens of a downloaded app that was not moved
    /// yet. launchd would be given a program that is soon gone.
    static var placePasses: Bool {
        (try? Bundle.main.bundleURL.resourceValues(forKeys: [.volumeIsReadOnlyKey]))?.volumeIsReadOnly == true
            || Bundle.main.bundlePath.contains("/AppTranslocation/")
    }

    private static var service: SMAppService { .agent(plistName: SyncPlaces.label + ".plist") }

    /// Registers the agent with launchd: once, again for another build or
    /// place of the app (launchd keeps the agent as it was registered), and
    /// always with `anew`.
    static func register(anew: Bool = false) async throws {
        let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? ""
        let from = Bundle.main.bundlePath + " " + build
        let service = service
        let current = service.status == .enabled && UserDefaults.standard.string(forKey: takenKey) == from
        if current && !anew { return }
        if service.status == .enabled { try await service.unregister() }
        try service.register()
        UserDefaults.standard.set(from, forKey: takenKey)
    }

    /// Whether the person turned the agent off in System Settings, Login
    /// Items.
    static var turnedOff: Bool { service.status == .requiresApproval }

    static func openSystemSettings() { SMAppService.openSystemSettingsLoginItems() }

    /// Ends the services (Quit).
    static func stop() { SyncPlaces.launchctl("kill", "SIGTERM") }
}

/// The app itself as a login item: Start at login.
struct AppLoginItem: LoginItem {
    func set(_ on: Bool) throws {
        let app = SMAppService.mainApp
        if on {
            if app.status != .enabled { try app.register() }
        } else if app.status == .enabled {
            try app.unregister()
        }
    }
}
