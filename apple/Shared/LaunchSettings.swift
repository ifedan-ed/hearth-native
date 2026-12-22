// The core's settings, read the same way by the app and its extensions
// (Info.plist from Config/Hearth.xcconfig; the Keychain group; the data
// folder in the App Group, so the File Provider and share extensions read
// and write the app's own store).

import Foundation
import HearthCore
import HearthKit
#if os(macOS)
import AppKit
#endif

/// What the core is made with. Each comes from one place: Info.plist
/// (Config/Hearth.xcconfig), except the server: the one chosen in the
/// sign-in's Server field (kept in the App Group, so the extensions use
/// it too), else the built-in Hearth. Test builds alone (Debug, and CI's builds with
/// Config/CI.xcconfig: HEARTH_TEST_SEAMS) also read the UI tests' settings
/// from the launch environment:
///   HEARTH_TEST_ORIGIN   the stand-in Hearth's address
///   HEARTH_TEST_RESET=1  start signed out with an empty data folder
///                        (once per process)
///   HEARTH_TEST_DATA_OF=ORIGIN that address's data folder, and the kept
///                        session bound to the address started with
///                        (offline test)
///   HEARTH_TEST_SERVER=ask the Server screen first (the runner's address
///                        is not used; with a reset, no server is kept)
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
///   HEARTH_TEST_NOTE=ID  open Notes and that note at start (the budget of
///                        opening a note, measured with no UI test
///                        attached); "list": Notes' list alone (its budget)
///   HEARTH_TEST_LIBRARY=shelf|ID|ID:jump  the Library at start: its
///                        shelf, the book ID opened from it a second
///                        later, or opened and then its last chapter gone
///                        to (the Library's budgets)
///   HEARTH_TEST_TYPE=N   then type N letters into it, one at a time (the
///                        typing budget)
///   HEARTH_TEST_PDF=PATH open that PDF on the PDF screen at start (the
///                        budget of its first page from the device's copy)
///   HEARTH_TEST_PDF_TURNS=N then turn N pages, one at a time (the page
///                        turn budget)
///   HEARTH_TEST_FLOOR=1  start as the floor: an empty window, no core
///                        (the cold start's machine cost, measured in the
///                        same run: ci/apple/ui-tests.sh)
///   HEARTH_TEST_NO_OFFER=1 the offers after sign-in (Contacts and
///                        Calendar) count as answered, for the flows that
///                        are not about them
///   HEARTH_TEST_RELEASE_KEY=KEY the updater trusts the stand-in's test
///                        release key instead of the built-in one
struct LaunchSettings {
    let origin: String
    let dataDir: URL
    let secrets: SecretStore
    /// The App Group (nil in the Mac's test build, which has none).
    var appGroup: String? { try? Self.value("HearthAppGroup") }

    /// The in-app updater of an ad hoc build on iPhone or iPad (Info.plist's
    /// HearthUpdater, Config/Hearth.xcconfig); nil for a store build or a Mac.
    @MainActor
    func makeUpdater(core: Hearth) throws -> Updater? {
        #if os(iOS)
        guard try Self.value("HearthUpdater") == "YES" else { return nil }
        #if HEARTH_TEST_SEAMS
        let key = try ProcessInfo.processInfo.environment["HEARTH_TEST_RELEASE_KEY"] ?? Self.value("HearthReleaseKey")
        #else
        let key = try Self.value("HearthReleaseKey")
        #endif
        return try Updater(core: core, releaseKey: key, packageName: Self.value("CFBundleIdentifier"))
        #else
        return nil
        #endif
    }

    /// The core over these settings, in the app: the device's platform
    /// and name are read here (UIKit's main actor) and kept in the App
    /// Group for the extensions, which have no main actor of their own to
    /// read them from.
    @MainActor
    func makeCore(observer: CoreObserver) throws -> Hearth {
        let (platform, name) = (Device.platform, Device.name)
        GroupStore.set("device-platform", platform)
        GroupStore.set("device-name", name)
        return try makeCore(observer: observer, platform: platform, deviceName: name)
    }

    /// The core in an extension: the platform and name the app kept.
    func makeExtensionCore(observer: CoreObserver) throws -> Hearth {
        try makeCore(observer: observer, platform: GroupStore.get("device-platform") ?? "ios",
                     deviceName: GroupStore.get("device-name") ?? "iPhone")
    }

    private func makeCore(observer: CoreObserver, platform: String, deviceName: String) throws -> Hearth {
        // The store, the cached files and the unsent work never go into
        // the device's backups (DataFolder).
        try DataFolder.keptOffBackups(dataDir)
        let config = CoreConfig(origin: origin, dataDir: dataDir.path, platform: platform, build: Device.build,
                                version: Device.version, deviceName: deviceName)
        return try Hearth(config: config, secrets: secrets, observer: observer)
    }

    enum Failure: Error, CustomStringConvertible {
        case missing(String)
        case badOrigin(String)
        case appGroup(String)
        /// No server typed yet: the app asks for one first (ServerView).
        case noServer
        var description: String {
            switch self {
            case .missing(let key): "Info.plist has no \(key)"
            case .badOrigin(let origin): "Hearth's address cannot be read: \(origin)"
            case .appGroup(let id): "No App Group container for \(id)"
            case .noServer: "No server chosen"
            }
        }
    }

    static func read() throws -> LaunchSettings {
        #if HEARTH_TEST_SEAMS
        let env = ProcessInfo.processInfo.environment
        // HEARTH_TEST_SERVER=ask: the Server screen's flow (no address
        // from the runner; the one typed is used, as in a release).
        let asks = env["HEARTH_TEST_SERVER"] == "ask"
        // A reset once per process: the app starts again after a server
        // is typed, and that start must not undo the first one's work.
        let resets = env["HEARTH_TEST_RESET"] == "1" && !resetDone
        resetDone = true
        // The kept server goes once per process (the start after one is
        // typed must keep it).
        if asks && env["HEARTH_TEST_RESET"] == "1" && !serverResetDone {
            serverResetDone = true
            GroupStore.set("server-origin", nil)
        }
        guard let origin = (asks ? nil : env["HEARTH_TEST_ORIGIN"]) ?? testOriginOfApp() ?? chosenServer else {
            // The reset's secrets go now; its data folder once a server is
            // typed (the next start, still counted as this one's reset).
            if resets {
                resetDone = false
                for key in ["session", "origin", "account", "sync-token", "sync-device"] {
                    KeychainStore(group: try value("HearthKeychainGroup")).delete(key: key)
                }
            }
            throw Failure.noServer
        }
        rememberTestOrigin(origin)
        // HEARTH_TEST_DATA_OF: another address's data folder (the offline
        // test: the stand-in's cache, an address where nothing answers).
        let dataOrigin = env["HEARTH_TEST_DATA_OF"] ?? origin
        let storage = try env["HEARTH_TEST_STORAGE"] == "1" ? Storage.testFile : Storage.device(dataOrigin)
        if resets {
            for key in ["session", "origin", "account", "sync-token", "sync-device"] { storage.secrets.delete(key: key) }
            try? FileManager.default.removeItem(at: storage.dataDir)
        }
        // The offline test's start (an address where nothing answers, over
        // the stand-in's data): the kept session is bound to its server
        // (the core reads it for no other), so the test binds it to the
        // address it starts with.
        if env["HEARTH_TEST_DATA_OF"] != nil, storage.secrets.get(key: "session") != nil {
            storage.secrets.set(key: "origin", value: origin)
        }
        #else
        guard let origin = chosenServer else { throw Failure.noServer }
        let storage = try Storage.device(origin)
        #endif
        return LaunchSettings(origin: origin, dataDir: storage.dataDir, secrets: storage.secrets)
    }

    /// The Hearth the app's associated domains name (Info.plist): its
    /// passkeys and universal links work in the app, and its data folder
    /// is the one the apps used before the Server field. Never a default.
    static var builtInServer: String? { try? value("HearthOrigin") }

    /// The Hearths whose passkeys this app can ask for itself: those its
    /// associated domains name (the built-in one and the public one). Every
    /// other Hearth's are asked for on its own page (WebSignIn).
    static var passkeyServers: [String] {
        var servers = [String]()
        if let builtIn = builtInServer { servers.append(builtIn) }
        if let host: String = try? value("HearthPublicHost"), !host.isEmpty { servers.append("https://" + host) }
        return servers
    }

    /// The server typed in the Server field, the last one used (kept in
    /// the App Group for the extensions); nil until one is typed.
    static var chosenServer: String? {
        GroupStore.get("server-origin")
    }

    /// Keeps `origin` as the server. The app then starts again over it
    /// (HearthApp's Restart).
    static func choose(server origin: String) throws {
        GroupStore.set("server-origin", origin)
    }

    /// An app from before the Server field, signed in to the built-in
    /// Hearth (its session kept): that server is the one it uses, kept
    /// once, so an update never signs anyone out or asks for an address.
    static func keepServerOfEarlierInstall() {
        #if !HEARTH_TEST_SEAMS
        guard chosenServer == nil, let builtIn = builtInServer, let group = try? value("HearthKeychainGroup"),
              KeychainStore(group: group).get(key: "account") != nil else { return }
        try? choose(server: builtIn)
        #endif
    }

    #if HEARTH_TEST_SEAMS
    /// The test reset was applied in this process.
    nonisolated(unsafe) private static var resetDone = false
    /// The Server screen's test cleared the kept server in this process.
    nonisolated(unsafe) private static var serverResetDone = false

    /// Test builds: the app keeps the address it was started with in the
    /// App Group, so its extensions (started by the system, with no test
    /// environment) talk to the same stand-in.
    private static func rememberTestOrigin(_ origin: String) {
        guard Bundle.main.bundlePath.hasSuffix(".app") else { return }
        GroupStore.set("test-origin", origin)
    }

    private static func testOriginOfApp() -> String? {
        guard !Bundle.main.bundlePath.hasSuffix(".app") else { return nil }
        return GroupStore.get("test-origin")
    }
    #endif

    /// Where the session and the cache live.
    private struct Storage {
        let dataDir: URL
        let secrets: SecretStore

        /// The Keychain group and the App Group container, shared with the
        /// extensions (N1): a data folder for each server (the built-in
        /// Hearth's is the one it always had).
        static func device(_ origin: String) throws -> Storage {
            // The App Group's container when the app names one (Hearth and
            // its extensions); else the app's own (Hearth Talk).
            let container: URL
            if let group = try? LaunchSettings.value("HearthAppGroup") {
                guard let shared = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) else {
                    throw Failure.appGroup(group)
                }
                container = shared
            } else {
                container = URL.libraryDirectory.deletingLastPathComponent()
            }
            let folder = ServerAddress.folder(for: origin, builtIn: try LaunchSettings.value("HearthOrigin"), base: try LaunchSettings.value("HearthDataFolder"))
            return Storage(dataDir: container.appending(path: "Library/Application Support/\(folder)", directoryHint: .isDirectory),
                           secrets: KeychainStore(group: try LaunchSettings.value("HearthKeychainGroup")))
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

    /// A link opened a moment after a PDF is on screen
    /// (HEARTH_TEST_LINK_OVER_PDF), test builds only.
    static var testLinkOverPdf: URL? {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_LINK_OVER_PDF"].flatMap(URL.init(string:))
        #else
        nil
        #endif
    }

    /// An office document "another app" hands over once signed in
    /// (HEARTH_TEST_HANDOVER, its name), test builds only: a small file
    /// made in the app's own Inbox, as the system's "Open in" leaves one
    /// (a UI test cannot drive another app's share sheet).
    static var testHandedOver: URL? {
        #if HEARTH_TEST_SEAMS
        guard let name = ProcessInfo.processInfo.environment["HEARTH_TEST_HANDOVER"] else { return nil }
        let inbox = FileManager.default.temporaryDirectory.appendingPathComponent("Inbox", isDirectory: true)
        try? FileManager.default.createDirectory(at: inbox, withIntermediateDirectories: true)
        let file = inbox.appendingPathComponent(name)
        try? Data("A document from another app.\n".utf8).write(to: file)
        return file
        #else
        return nil
        #endif
    }

    /// Whether a fresh start was asked for (HEARTH_TEST_RESET), test builds
    /// only: the app's own settings are emptied too.
    static var testReset: Bool {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_RESET"] == "1"
        #else
        false
        #endif
    }

    /// Whether the offers after sign-in count as answered
    /// (HEARTH_TEST_NO_OFFER), test builds only.
    static var testSkipsOffers: Bool {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_NO_OFFER"] == "1"
        #else
        false
        #endif
    }

    /// Start as the floor's empty window (HEARTH_TEST_FLOOR), test builds only.
    static var testFloor: Bool {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_FLOOR"] == "1"
        #else
        false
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

    /// The Library at start (HEARTH_TEST_LIBRARY), test builds only.
    static var testLibrary: String? {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_LIBRARY"]
        #else
        nil
        #endif
    }

    /// The book to open from the shelf (HEARTH_TEST_LIBRARY=ID or ID:jump).
    static var testBook: Int64? {
        testLibrary.flatMap { Int64($0.split(separator: ":").first ?? "") }
    }

    /// The note to open at start (HEARTH_TEST_NOTE), test builds only.
    static var testOpenNote: String? {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_NOTE"]
        #else
        nil
        #endif
    }

    /// The PDF to open at start (HEARTH_TEST_PDF), test builds only.
    static var testOpenPdf: String? {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_PDF"]
        #else
        nil
        #endif
    }

    /// How many pages to turn in it (HEARTH_TEST_PDF_TURNS), test builds only.
    static var testPdfTurns: Int {
        #if HEARTH_TEST_SEAMS
        Int(ProcessInfo.processInfo.environment["HEARTH_TEST_PDF_TURNS"] ?? "") ?? 0
        #else
        0
        #endif
    }

    /// How many letters to type into that note (HEARTH_TEST_TYPE), test
    /// builds only.
    static var testTypes: Int {
        #if HEARTH_TEST_SEAMS
        Int(ProcessInfo.processInfo.environment["HEARTH_TEST_TYPE"] ?? "") ?? 0
        #else
        0
        #endif
    }

    static func value(_ key: String) throws -> String {
        guard let v = Bundle.main.object(forInfoDictionaryKey: key) as? String, !v.isEmpty else {
            throw Failure.missing(key)
        }
        return v
    }
}
