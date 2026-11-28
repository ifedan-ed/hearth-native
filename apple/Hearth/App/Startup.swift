// Making the core once per process: its settings from Info.plist, the
// Keychain, the data folder in the App Group.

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
    case failed(String)

    @MainActor
    static func start() -> Startup {
        // First, so the cold start's own part is measured from here.
        let log = Logger(subsystem: "com.danvics.hearth", category: "budget")
        let budgets = Budgets(sinceProcessStart: ProcessClock.sinceStart) { measurement in
            log.notice("\(measurement.line, privacy: .public)")
        }
        do {
            let began = ContinuousClock.now
            let settings = try LaunchSettings.read()
            let events = CoreEvents()
            let config = CoreConfig(origin: settings.origin, dataDir: settings.dataDir.path,
                                    platform: Device.platform, build: Device.build, version: Device.version)
            let core = try Hearth(config: config, secrets: settings.secrets, observer: events)
            let made = ContinuousClock.now
            guard let origin = URL(string: settings.origin) else { throw LaunchSettings.Failure.badOrigin(settings.origin) }
            let app = AppModel(core: core, events: events.stream, budgets: budgets, links: LinkRouter(origin: origin))
            let resumed = ContinuousClock.now
            // Where the start's own time goes (settings and the core; the
            // kept session and the cache opened).
            log.notice("budget start core-ms=\(BudgetMeasurement.ms(made - began), privacy: .public) resume-ms=\(BudgetMeasurement.ms(resumed - made), privacy: .public)")
            return .ready(app)
        } catch {
            return .failed(CoreErrors.message(error))
        }
    }
}

/// What the core is made with. Each comes from one place: Info.plist
/// (Config/Hearth.xcconfig). Test builds alone (Debug, and CI's builds with
/// Config/CI.xcconfig: HEARTH_TEST_SEAMS) also read the UI tests' settings
/// from the launch environment:
///   HEARTH_TEST_ORIGIN   the stand-in Hearth's address
///   HEARTH_TEST_RESET=1  start signed out with an empty data folder
///   HEARTH_TEST_STORAGE=1 keep the session in a file in the app's
///                        temporary folder (the Mac's ad hoc test build
///                        has no Keychain group: Config/CI.xcconfig)
///   HEARTH_TEST_APPEARANCE=dark the Mac app in dark (the simulators'
///                        appearance is set with simctl)
///   HEARTH_TEST_LINK=URL  a link handed to the app at start, as onOpenURL
///                        hands one (a link opened by a UI test reaches a
///                        second copy of the app, not the test's)
///   HEARTH_TEST_OPEN=PATH open that folder at start (the budget of a
///                        folder's first rows, measured with no UI test
///                        attached: ci/apple/ui-tests.sh)
struct LaunchSettings {
    let origin: String
    let dataDir: URL
    let secrets: SecretStore

    enum Failure: Error, CustomStringConvertible {
        case missing(String)
        case badOrigin(String)
        case appGroup(String)
        var description: String {
            switch self {
            case .missing(let key): "Info.plist has no \(key)"
            case .badOrigin(let origin): "Hearth's address cannot be read: \(origin)"
            case .appGroup(let id): "No App Group container for \(id)"
            }
        }
    }

    static func read() throws -> LaunchSettings {
        #if HEARTH_TEST_SEAMS
        let env = ProcessInfo.processInfo.environment
        let origin = try env["HEARTH_TEST_ORIGIN"] ?? value("HearthOrigin")
        let storage = try env["HEARTH_TEST_STORAGE"] == "1" ? Storage.testFile : Storage.device
        if env["HEARTH_TEST_RESET"] == "1" {
            for key in ["session", "account", "sync-token", "sync-device"] { storage.secrets.delete(key: key) }
            try? FileManager.default.removeItem(at: storage.dataDir)
        }
        #else
        let origin = try value("HearthOrigin")
        let storage = try Storage.device
        #endif
        return LaunchSettings(origin: origin, dataDir: storage.dataDir, secrets: storage.secrets)
    }

    /// Where the session and the cache live.
    private struct Storage {
        let dataDir: URL
        let secrets: SecretStore

        /// The Keychain group and the App Group container, shared with the
        /// extensions (N1).
        static var device: Storage {
            get throws {
                let group = try LaunchSettings.value("HearthAppGroup")
                guard let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) else {
                    throw Failure.appGroup(group)
                }
                return Storage(dataDir: container.appending(path: "Library/Application Support/Hearth", directoryHint: .isDirectory),
                               secrets: KeychainStore(group: try LaunchSettings.value("HearthKeychainGroup")))
            }
        }

        #if HEARTH_TEST_SEAMS
        static var testFile: Storage {
            let dir = FileManager.default.temporaryDirectory.appending(path: "HearthTest", directoryHint: .isDirectory)
            return Storage(dataDir: dir, secrets: FileSecretStore(file: dir.deletingLastPathComponent().appending(path: "hearth-test-secrets.json")))
        }
        #endif
    }

    /// The Mac app's appearance for the UI tests (HEARTH_TEST_APPEARANCE).
    @MainActor
    static func applyTestAppearance() {
        #if HEARTH_TEST_SEAMS && os(macOS)
        if ProcessInfo.processInfo.environment["HEARTH_TEST_APPEARANCE"] == "dark" {
            NSApplication.shared.appearance = NSAppearance(named: .darkAqua)
        }
        #endif
    }

    /// A link to open at start (HEARTH_TEST_LINK), test builds only.
    static var testLink: URL? {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_LINK"].flatMap(URL.init(string:))
        #else
        nil
        #endif
    }

    /// The folder to open at start (HEARTH_TEST_OPEN), test builds only.
    static var testOpenPath: String? {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_OPEN"]
        #else
        nil
        #endif
    }

    private static func value(_ key: String) throws -> String {
        guard let v = Bundle.main.object(forInfoDictionaryKey: key) as? String, !v.isEmpty else {
            throw Failure.missing(key)
        }
        return v
    }
}
