// The models over the real core, against the stand-in Hearth
// (core/crates/standin), started by the lane (ci/lanes/swift.sh, the
// Apple quick lane) at HN_STANDIN_ORIGIN.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
import HearthCore
import Testing
@testable import HearthKit

/// The secret store in memory (the app's is the Keychain).
final class MemorySecrets: SecretStore, @unchecked Sendable {
    private let lock = NSLock()
    private var values: [String: String] = [:]
    func get(key: String) -> String? { lock.withLock { values[key] } }
    func set(key: String, value: String) { lock.withLock { values[key] = value } }
    func delete(key: String) { lock.withLock { _ = values.removeValue(forKey: key) } }
    /// Every value kept (the tests read the mailed code's state from it).
    var all: [String] { lock.withLock { Array(values.values) } }
}

let standin = ProcessInfo.processInfo.environment["HN_STANDIN_ORIGIN"]

/// Something a main-actor closure sets, for a test to read.
@MainActor
final class Flag {
    var on = false
}

/// A core of its own: a fresh data folder, the secrets given.
func makeCore(_ secrets: MemorySecrets, events: CoreEvents = CoreEvents(), dir: URL? = nil,
              origin: String? = nil) throws -> (Hearth, URL) {
    let dir = dir ?? FileManager.default.temporaryDirectory.appendingPathComponent("hearthkit-\(UUID().uuidString)")
    let config = CoreConfig(origin: origin ?? standin!, dataDir: dir.path, platform: "ios", build: 1, version: "0.1.0",
                            deviceName: "Test iPhone")
    let core = try Hearth(config: config, secrets: secrets, observer: events)
    // The app in front, as HearthApp tells the core at start: the account's
    // live connection opens once someone signs in.
    core.liveFront(front: true)
    return (core, dir)
}

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct StandinTests {
    @Test func demoSignsInAndListsFoldersFirst() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.signIn.login = "demo"
        app.signIn.password = "demo"
        await app.signIn.submitCredentials()
        let account = try #require(app.account)
        #expect(account.displayName == "Demo Person" && account.apps.first?.id == "files")
        let root = app.files!.root
        await root.refresh()
        try await until { root.count == 7 }
        #expect((0..<4).allSatisfy { root.entry(at: $0)?.isDir == true })
        #expect(root.entry(at: 4)?.name == "Budget 2026.xlsx")
    }

    /// Hearth's remote wipe: a 401 `device_wiped` (the stand-in's account
    /// `wipe`, after POST /standin/wipe) runs the app's wipe, then shows
    /// sign-in; the core's account data is gone from its folder.
    // Known problem (macOS, GitHub's quick job, run 49091420835): `wiped.on`
    // read false once after the account was gone; passes on Linux and on
    // the rerun. docs/todo.md.
    @Test func aWipedDeviceRunsTheWipeAndSignsOut() async throws {
        let events = CoreEvents()
        let (core, dir) = try makeCore(MemorySecrets(), events: events)
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let wiped = Flag()
        app.wipe = { wiped.on = true }
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.signIn.login = "wipe"
        app.signIn.password = "wipe"
        await app.signIn.submitCredentials()
        #expect(app.account?.username == "wipe")
        await app.files!.root.refresh()
        var r = URLRequest(url: URL(string: standin! + "/standin/wipe")!)
        r.httpMethod = "POST"
        _ = try await URLSession.shared.data(for: r)
        await app.files?.root.refresh()
        try await until { app.account == nil }
        #expect(wiped.on)
        let left = (try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? []
        #expect(!left.contains { $0.hasPrefix("account-") })
        // No reset after it: the suites run side by side on one stand-in,
        // and a reset would undo what another test just changed (a
        // favourite); the wipe touches the account `wipe` alone.
    }

    @Test func twoFactorWithACode() async throws {
        let (core, _) = try makeCore(MemorySecrets())
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        app.signIn.login = "twofa"
        app.signIn.password = "twofa"
        await app.signIn.submitCredentials()
        #expect(app.signIn.stage == .secondFactor(methods: [.totp, .backupCode]))
        app.signIn.code = "000000"
        await app.signIn.submitCode()
        #expect(app.signIn.error == "Wrong code")
        app.signIn.code = "123 456"
        await app.signIn.submitCode()
        #expect(app.account?.username == "twofa")
    }

    /// Plan 5.4: a folder of 10,000 entries shows its first rows within
    /// 50 ms of opening, from the cache. Measured here from the model being
    /// made to its first page read (the app adds the drawing; the Apple
    /// full lane measures that on the simulators).
    @Test func bigFolderFirstRowsWithinBudget() async throws {
        let secrets = MemorySecrets()
        let events = CoreEvents()
        let (core, dir) = try makeCore(secrets, events: events)
        _ = try await core.signIn(login: "demo", password: "demo")
        _ = try await core.refreshFolder(path: "/Big")
        // A new process over the same device: resume, then open /Big.
        let (again, _) = try makeCore(secrets, dir: dir)
        let app = AppModel(core: again, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        var best = Duration.seconds(1)
        for _ in 0..<5 {
            let files = FilesModel(core: again, budgets: budgets())
            let start = ContinuousClock.now
            let big = files.folder("/Big")
            let first = big.entry(at: 0)
            best = min(best, ContinuousClock.now - start)
            #expect(big.count == 10_000 && first?.name == "folder 00000")
        }
        print(BudgetMeasurement.folderFirstRows(entries: 10_000, best, toView: nil, pagesRead: 1).line)
        #expect(best < .milliseconds(50))
        #expect(app.account?.username == "demo")
    }

    /// The mailed code typed, then the link: signed in where it was asked
    /// for (the state kept here), asked first anywhere else.
    @Test func mailedCodeAndItsLink() async throws {
        let secrets = MemorySecrets()
        let (core, _) = try makeCore(secrets)
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        app.signIn.login = "demo@example.org"
        await app.signIn.mailCode()
        #expect(app.signIn.stage == .emailCode(address: "demo@example.org"))
        let kept = secrets.all.joined(separator: " ")
        let found = try #require(kept.range(of: "st-[0-9]+", options: .regularExpression))
        let state = String(kept[found])
        let link = URL(string: "\(standin!)/app/signin/code#a=demo%40example.org&c=123456&s=\(state)")!
        await app.signIn.openLink(link)
        #expect(app.account?.username == "demo")

        let (other, _) = try makeCore(MemorySecrets())
        let elsewhere = AppModel(core: other, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        await elsewhere.signIn.openLink(link)
        #expect(elsewhere.signIn.stage == .otherDevice(address: "demo@example.org", code: "123456"))
        #expect(elsewhere.account == nil)
        await elsewhere.signIn.signInHere()
        #expect(elsewhere.account?.username == "demo")

        // A web screen's ticket for the signed-in account.
        await elsewhere.openWeb("/mail")
        let screen = try #require(elsewhere.webScreen)
        #expect(screen.exchange.path == "/api/v1/auth/web-ticket/exchange")
    }

    @Test func connectsTheDevice() async throws {
        let (core, _) = try makeCore(MemorySecrets())
        _ = try await core.signIn(login: "demo", password: "demo")
        let m = SyncConnectModel(core: core, sleep: { _ in try await Task.sleep(for: .milliseconds(10)) })
        final class Browser: BrowserPresenter {
            var url: URL?
            func present(_ url: URL) { self.url = url }
            func dismiss() {}
        }
        let browser = Browser()
        m.connect(deviceName: "Test", browser: browser)
        await m.finished()
        #expect(m.state == .connected(deviceID: "d_1"))
        #expect(browser.url?.path == "/connect/g_standin")
        #expect(SyncConnectModel(core: core).state == .connected(deviceID: "d_1"))
    }
}

/// Waits up to two seconds for `condition` (the core's folder_changed
/// arrives through the event stream).
@MainActor
func until(_ condition: () -> Bool) async throws {
    for _ in 0..<200 where !condition() {
        try await Task.sleep(for: .milliseconds(10))
    }
    #expect(condition())
}

/// The File Provider's catalog and the share sheet's queue over the real
/// core and the stand-in (only in folders no other test reads).
@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct ProviderTests {
    /// Plan 5.4: a folder of 1,000 items enumerated in 50 ms (here: the
    /// first 1,000 of /Big, page by page, as the system asks for them).
    @Test func aThousandItemsWithinBudget() async throws {
        let (core, _) = try makeCore(MemorySecrets())
        _ = try await core.signIn(login: "demo", password: "demo")
        _ = try await core.refreshFolder(path: "/")
        _ = try await core.refreshFolder(path: "/Big")
        let catalog = ProviderCatalog(core: core)
        let big = try #require(try core.folderId(path: "/Big"))
        let start = ContinuousClock.now
        var items: [FileEntry] = []
        var offset: UInt64? = 0
        while let o = offset, items.count < 1000 {
            let page = try catalog.page(String(big), from: o)
            items += page.items
            offset = page.next
        }
        let took = ContinuousClock.now - start
        print("budget provider-enumerate items=\(items.count) ms=\(BudgetMeasurement.ms(took))")
        #expect(items.count >= 1000)
        // Held where the core is the release build (the macOS lane); the
        // Linux lane's debug core only prints it.
        if ProcessInfo.processInfo.environment["HN_CORE_DEBUG"] != "1" { #expect(took < .milliseconds(50)) }
        #expect(catalog.parentIdentifier(items[0]) == String(big))
        #expect(catalog.path(of: ProviderCatalog.identifier(items[0])) == items[0].path)
        let docs = try #require(try core.fileEntry(path: "/Documents"))
        #expect(catalog.parentIdentifier(docs) == ProviderCatalog.root)
        let changes = try catalog.changes(since: 0)
        #expect(!changes.updated.isEmpty && changes.anchor > 0)
    }

    @Test func theShareSheetQueuesUploads() async throws {
        let (core, _) = try makeCore(MemorySecrets())
        _ = try await core.signIn(login: "demo", password: "demo")
        let picked = FileManager.default.temporaryDirectory.appendingPathComponent("shared-\(UUID().uuidString).txt")
        try Data("from the share sheet".utf8).write(to: picked)
        let ids = try queueUploads(core: core, files: [picked], into: "/Notes")
        #expect(ids.count == 1)
        #expect(FileManager.default.fileExists(atPath: picked.path), "the sheet's own file stays")
        let run = try await core.runTransfers(budgetMs: 10_000, only: ids)
        #expect(run.finished == 1)
        _ = try await core.refreshFolder(path: "/Notes")
        #expect(try core.fileEntry(path: "/Notes/\(picked.lastPathComponent)") != nil)
    }
}

