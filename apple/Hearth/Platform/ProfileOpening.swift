// The platform's own pieces of the Contacts and Calendar setup: opening
// the configuration profile the way each platform installs one, opening
// Settings at the nearest place apps may open, and the store the setup
// keeps its per-account values in.

import Foundation
import HearthKit
import os
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// Opens the profile's one-time address. iPhone and iPad: in Safari
/// (UIApplication.open), which asks to allow the download and hands the
/// profile to Settings ("Profile Downloaded"); a Safari view controller
/// cannot, as profiles do not install from it. Mac: the app fetches the
/// profile itself and opens the file, which System Settings takes into
/// Device Management.
@MainActor
struct SystemProfileOpener: ProfileOpener {
    /// The Mac's download of the profile failed.
    enum Failure: Error, CustomStringConvertible {
        case badAnswer(Int)
        var description: String {
            switch self {
            case .badAnswer(let status): "Hearth answered \(status) for the profile"
            }
        }
    }

    func open(_ url: URL) async throws {
        #if os(iOS)
        // UIApplication.open's answer is not evidence about the profile: on
        // an iPhone (1.3.0 build 9, live Hearth) it answered false while
        // Safari downloaded the profile and Settings offered to install it.
        // Taking false for a failure revoked the password of the profile
        // the person then installed. What follows the open (Downloaded,
        // then Added once the accounts sign in) is read from Hearth, so
        // the answer is only logged.
        let opened = await UIApplication.shared.open(url)
        if !opened { Self.log.notice("the system answered false to opening the profile's address") }
        #else
        // Only a download that failed is a failure (the bytes never reached
        // the device); NSWorkspace's answer is logged, as iOS's is.
        let file = try await Self.download(url)
        if !NSWorkspace.shared.open(file) { Self.log.notice("the system answered false to opening the profile") }
        Self.removeLater(file)
        #endif
    }

    private static let log = Logger(subsystem: "com.danvics.hearth", category: "contacts")

    #if os(macOS)
    /// The profile's bytes into the app's temporary folder (URLSession
    /// works off the main thread; the address works once).
    private static func download(_ url: URL) async throws -> URL {
        let (data, response) = try await URLSession.shared.data(from: url)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard status == 200 else { throw Failure.badAnswer(status) }
        let file = FileManager.default.temporaryDirectory.appending(path: "Hearth.mobileconfig")
        try data.write(to: file, options: .atomic)
        return file
    }

    /// The file carries the app password: removed once System Settings has
    /// had time to read it (it keeps its own copy of a profile it was
    /// handed). A minute is ample; the folder is the app's own temporary
    /// one, which the system also empties.
    private static func removeLater(_ file: URL) {
        Task {
            try? await Task.sleep(for: .seconds(60))
            try? FileManager.default.removeItem(at: file)
        }
    }
    #endif
}

/// The system's apps that show Hearth's contacts, calendars and tasks once
/// the profile is installed (the app has no screens of its own for them).
/// iOS opens Calendar and Reminders by their public addresses (calshow:,
/// x-apple-reminderkit:); Contacts has none, so it is left out there. The
/// Mac opens all three by bundle identifier.
@MainActor
enum SystemApp: String, CaseIterable {
    case contacts, calendar, reminders

    var title: String {
        switch self {
        case .contacts: "Open Contacts"
        case .calendar: "Open Calendar"
        case .reminders: "Open Reminders"
        }
    }

    /// The ones this platform can open.
    static var available: [SystemApp] {
        #if os(iOS)
        [.calendar, .reminders]
        #else
        allCases
        #endif
    }

    func open() {
        #if os(iOS)
        let address = self == .calendar ? "calshow:" : "x-apple-reminderkit://"
        if let url = URL(string: address) { UIApplication.shared.open(url) }
        #else
        let id = switch self {
        case .contacts: "com.apple.AddressBook"
        case .calendar: "com.apple.iCal"
        case .reminders: "com.apple.reminders"
        }
        if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) {
            NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
        }
        #endif
    }
}

/// Settings, as near the profiles as an app may open it: iOS opens only
/// the app's own page in Settings (no public address reaches General >
/// VPN & Device Management); the Mac opens System Settings' Device
/// Management pane.
@MainActor
enum SystemSettings {
    static func open() {
        #if os(iOS)
        if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
        #else
        if let url = URL(string: "x-apple.systempreferences:com.apple.Profiles-Settings.extension") {
            NSWorkspace.shared.open(url)
        }
        #endif
    }
}

/// The setup's per-account values in the app's UserDefaults (none of them
/// is a secret: the app password lives only in the profile).
@MainActor
final class DefaultsSettings: SettingsStore {
    private let defaults = UserDefaults.standard

    func string(_ key: String) -> String? { defaults.string(forKey: key) }
    func set(_ value: String?, _ key: String) { defaults.set(value, forKey: key) }
    func removeAll(prefix: String) {
        for key in defaults.dictionaryRepresentation().keys where key.hasPrefix(prefix) { defaults.removeObject(forKey: key) }
    }

    /// The store, emptied first when a test build starts afresh
    /// (HEARTH_TEST_RESET), as the session and the cache are.
    static func make() -> DefaultsSettings {
        let store = DefaultsSettings()
        if LaunchSettings.testReset { store.removeAll(prefix: ContactsSetupModel.storePrefix) }
        return store
    }
}
