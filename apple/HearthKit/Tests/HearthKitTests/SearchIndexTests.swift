// The system's search index: which files it holds, what a pass changes,
// the passes against a core and an index in memory, and where a result
// and the quick actions lead in the app.

import Foundation
import HearthCore
import Testing
@testable import HearthKit

/// The system's index in memory: what it holds, and what was asked of it.
actor MemoryFilesIndex: SystemIndex {
    private(set) var held: [String: IndexedFile] = [:]
    private(set) var puts = 0
    private(set) var removes = 0
    private(set) var clears = 0
    /// The next put fails (the system refused it).
    var failing = false

    func fail(_ on: Bool) { failing = on }

    func put(_ files: [IndexedFile]) async throws {
        if failing { throw CoreError.Offline }
        puts += 1
        for f in files { held[f.identifier] = f }
    }

    func remove(_ identifiers: [String]) async throws {
        removes += 1
        for id in identifiers { held[id] = nil }
    }

    func removeAll() async throws {
        clears += 1
        held = [:]
    }
}

private func listed(_ path: String, dir: Bool = false, preview: Bool = false, mtime: Int64 = 0) -> ListEntry {
    var e = entry(path, dir: dir)
    e.hasPreview = preview
    e.mtimeMs = mtime
    return ListEntry(entry: e, owner: "", role: "", shareId: 0, atMs: 0)
}

/// A record file of its own for each test.
private func recordFile() -> URL {
    FileManager.default.temporaryDirectory.appendingPathComponent("index-\(UUID().uuidString)/record.json")
}

private func link(_ path: String, dir: Bool = false) -> String {
    LinkRouter.link(to: path, isDir: dir)!.absoluteString
}

struct SearchIndexPlanTests {
    @Test func recentFirstThenFavouritesOnceEachWithinTheLimit() {
        let recent = [entry("/Docs/a.pdf"), entry("/b.txt")]
        let favourites = [entry("/b.txt"), entry("/Docs", dir: true), entry("", id: 9), entry("/c.txt")]
        let files = SearchIndexPlan.files(recent: recent, favourites: favourites, thumbnails: ["/Docs/a.pdf": "/t/1"], limit: 3)
        #expect(files.map(\.name) == ["a.pdf", "b.txt", "Docs"])
        #expect(files[0].identifier == "hearth:///file/Docs/a.pdf" && files[0].folder == "Docs")
        #expect(files[0].thumbnail == "/t/1" && files[1].thumbnail == nil)
        #expect(files[1].folder == "My files")
        #expect(files[2].isDir && files[2].identifier == "hearth:///files/all/Docs")
    }

    @Test func aPassPutsWhatChangedAndRemovesWhatLeft() {
        let files = SearchIndexPlan.files(recent: [entry("/a.txt"), entry("/b.txt")], favourites: [], thumbnails: [:], limit: 10)
        let first = SearchIndexPlan.changes(indexed: [:], files: files)
        #expect(first.put == files && first.remove.isEmpty)
        var indexed = Dictionary(uniqueKeysWithValues: files.map { ($0.identifier, $0.signature) })
        #expect(SearchIndexPlan.changes(indexed: indexed, files: files).put.isEmpty)
        // b.txt got a thumbnail; a.txt was deleted; c.txt is new.
        let next = SearchIndexPlan.files(recent: [entry("/b.txt"), entry("/c.txt")], favourites: [],
                                         thumbnails: ["/b.txt": "/t/b"], limit: 10)
        let second = SearchIndexPlan.changes(indexed: indexed, files: next)
        #expect(second.put.map(\.name) == ["b.txt", "c.txt"])
        #expect(second.remove == [link("/a.txt")])
        indexed = [:]
        #expect(SearchIndexPlan.changes(indexed: indexed, files: []).remove.isEmpty)
    }
}

struct SearchIndexerTests {
    @Test func indexesTheListsFromTheDeviceAndFollowsTheirChanges() async {
        let core = FakeCore()
        core.lists[.recent] = [listed("/Photos/sea.jpg", preview: true, mtime: 86_400_000), listed("/a.txt")]
        core.lists[.favourites] = [listed("/Docs", dir: true)]
        core.thumbnails = ["/Photos/sea.jpg": "/thumbs/7-e-96"]
        let index = MemoryFilesIndex()
        let passes = Counter()
        let indexer = SearchIndexer(core: core, index: index, record: recordFile(), indexed: { passes.add() })

        await indexer.run()
        var held = await index.held
        #expect(held.count == 3)
        let sea = held[link("/Photos/sea.jpg")]
        #expect(sea?.thumbnail == "/thumbs/7-e-96" && sea?.folder == "Photos")
        #expect(sea?.changed == Date(timeIntervalSince1970: 86_400))
        #expect(held[link("/Docs", dir: true)]?.isDir == true)
        // Nothing was fetched: only the device's lists and kept thumbnails were read.
        #expect(core.calls.isEmpty)

        // Nothing changed: the system is not asked again.
        await indexer.run()
        #expect(await index.puts == 1)
        #expect(passes.value == 1)

        // a.txt deleted, the folder no longer a favourite, one new file.
        core.lists[.recent] = [listed("/Photos/sea.jpg", preview: true, mtime: 86_400_000), listed("/new.txt")]
        core.lists[.favourites] = []
        await indexer.run()
        held = await index.held
        #expect(held.keys.sorted() == [link("/Photos/sea.jpg"), link("/new.txt")].sorted())
        #expect(await index.puts == 2)
        #expect(passes.value == 2)
    }

    @Test func theRecordOutlivesTheProcessAndEverythingIsPutAgainAfterAWeek() async {
        let core = FakeCore()
        core.lists[.recent] = [listed("/a.txt"), listed("/b.txt")]
        let index = MemoryFilesIndex()
        let record = recordFile()
        let clock = Clock(Date(timeIntervalSince1970: 1_000_000))
        await SearchIndexer(core: core, index: index, record: record, now: clock.now).run()
        // The next start: the same record, nothing to do.
        let again = SearchIndexer(core: core, index: index, record: record, now: clock.now)
        await again.run()
        #expect(await index.puts == 1)
        // Six days on, still nothing; after a week the system may have
        // dropped the items: all are put again, once.
        clock.advance(6 * 24 * 3600)
        await again.run()
        #expect(await index.puts == 1)
        clock.advance(24 * 3600)
        await again.run()
        #expect(await index.puts == 2)
        await again.run()
        #expect(await index.puts == 2)
    }

    @Test func aRefusedPutIsTriedAgain() async {
        let core = FakeCore()
        core.lists[.recent] = [listed("/a.txt")]
        let index = MemoryFilesIndex()
        let indexer = SearchIndexer(core: core, index: index, record: recordFile())
        await index.fail(true)
        await indexer.run()
        #expect(await index.held.isEmpty)
        await index.fail(false)
        await indexer.run()
        #expect(await index.held.count == 1)
    }

    @Test func holdsFiveHundredAtMost() async {
        let core = FakeCore()
        core.lists[.recent] = (0..<400).map { listed("/r\($0).txt") }
        core.lists[.favourites] = (0..<400).map { listed("/f\($0).txt") }
        let index = MemoryFilesIndex()
        await SearchIndexer(core: core, index: index, record: recordFile()).run()
        let held = await index.held
        #expect(held.count == SearchIndexer.limit && SearchIndexer.limit == 500)
        #expect(held[link("/r399.txt")] != nil && held[link("/f99.txt")] != nil && held[link("/f100.txt")] == nil)
    }

    @Test func signOutAndWipeClearEverything() async {
        let core = FakeCore()
        core.lists[.recent] = [listed("/a.txt")]
        let index = MemoryFilesIndex()
        let record = recordFile()
        let indexer = SearchIndexer(core: core, index: index, record: record)
        await indexer.run()
        #expect(FileManager.default.fileExists(atPath: record.path))

        core.signedOutLists = true
        await indexer.clear()
        #expect(await index.held.isEmpty)
        #expect(await index.clears == 1)
        #expect(!FileManager.default.fileExists(atPath: record.path))
        // Signed out: a late change report indexes nothing.
        await indexer.run()
        #expect(await index.held.isEmpty)

        // The next account starts from nothing.
        core.signedOutLists = false
        core.lists[.recent] = [listed("/other.txt")]
        await indexer.run()
        #expect(await index.held.keys.sorted() == [link("/other.txt")])
    }

    @Test func aBurstOfChangesIsOnePassAfterTheyHaveSettled() async {
        let core = FakeCore()
        core.lists[.recent] = [listed("/a.txt")]
        let index = MemoryFilesIndex()
        let indexer = SearchIndexer(core: core, index: index, record: recordFile(), settle: .milliseconds(80))
        for _ in 0..<20 { indexer.changed() }
        // Not at once: the start of the app is never a pass.
        try? await Task.sleep(for: .milliseconds(20))
        #expect(await index.puts == 0)
        await until { await index.puts == 1 }
        try? await Task.sleep(for: .milliseconds(150))
        #expect(await index.puts == 1)
    }
}

struct RecentFileTests {
    @Test func theNewestRecentFilesFromTheDevice() {
        let core = FakeCore()
        core.lists[.recent] = [listed("/Docs/a.pdf"), listed("/Folder", dir: true), listed("/b.txt"), listed("/c.txt")]
        let newest = RecentFile.newest(core: core, limit: 3)
        #expect(newest == [RecentFile(path: "/Docs/a.pdf", name: "a.pdf", folder: "Docs"),
                           RecentFile(path: "/b.txt", name: "b.txt", folder: "My files")])
        #expect(RecentFile.among(core: core, paths: ["/c.txt", "/gone.txt"], limit: 10).map(\.path) == ["/c.txt"])
        core.signedOutLists = true
        #expect(RecentFile.newest(core: core, limit: 3).isEmpty)
    }
}

@MainActor
struct SystemRouteTests {
    private func signedIn(_ core: FakeCore) -> AppModel {
        core.kept = account()
        return AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
    }

    @Test func aResultOfTheSystemsSearchGoesThroughTheLinkRouting() {
        let app = signedIn(FakeCore())
        // What the index holds for a file is the link a tap hands back.
        let file = SearchIndexPlan.files(recent: [entry("/Docs/a.pdf")], favourites: [entry("/Docs", dir: true)],
                                         thumbnails: [:], limit: 10)
        #expect(app.open(URL(string: file[0].identifier)!))
        #expect(app.route == .file("/Docs/a.pdf"))
        app.routeOpened()
        #expect(app.open(URL(string: file[1].identifier)!))
        #expect(app.route == .folder("/Docs"))
    }

    @Test func theQuickActionsAreRoutesTheShellTakes() {
        let app = signedIn(FakeCore())
        app.follow(.search("annual report"))
        #expect(app.route == .search("annual report"))
        app.routeOpened()
        app.follow(.scan)
        #expect(app.route == .scan)
        app.routeOpened()
        #expect(app.route == nil)
    }

    @Test func theyWaitForSignIn() async {
        let core = FakeCore()
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        app.follow(.file("/a.txt"))
        #expect(app.phase == .signedOut && app.route == .file("/a.txt"))
    }

    @Test func aLinkedFileIsReadWithItsFolderWhenTheDeviceNeverListedIt() async {
        let core = FakeCore()
        let app = signedIn(core)
        let files = app.files!
        core.rows["/"] = [entry("/a.txt")]
        #expect(await files.linkedFile("/a.txt")?.name == "a.txt")
        #expect(core.calls.isEmpty)

        core.onHearth["/Docs"] = [entry("/Docs/b.pdf")]
        #expect(await files.linkedFile("/Docs/b.pdf")?.name == "b.pdf")
        #expect(core.calls == ["refresh /Docs"])

        #expect(await files.linkedFile("/Docs/gone.pdf") == nil)
        #expect(files.notice == "File not found")
    }

    /// A link into Files (`/files/all/<path>`, a Copilot card's Open)
    /// that names a file is that file, opened over its folder; a folder,
    /// the top and a path not found are left to the folder's screen,
    /// with no notice of their own.
    @Test func aLinkIntoFilesNamesAFileOrLeavesItToTheFolder() async {
        let core = FakeCore()
        let app = signedIn(core)
        let files = app.files!
        core.rows["/"] = [entry("/Docs", dir: true, id: 2), entry("/Sketch.svg", id: 3)]
        #expect(await files.fileAtLink("/Sketch.svg")?.name == "Sketch.svg")
        #expect(await files.fileAtLink("/Docs") == nil)
        #expect(await files.fileAtLink("/") == nil)
        #expect(core.calls.isEmpty)

        core.onHearth["/Docs"] = [entry("/Docs/Oxygen.svg", id: 4)]
        #expect(await files.fileAtLink("/Docs/Oxygen.svg")?.path == "/Docs/Oxygen.svg")
        #expect(core.calls == ["refresh /Docs"])
        #expect(await files.fileAtLink("/Docs/gone") == nil)
        #expect(files.notice == nil)
    }

    /// A link by number leads to the file where Hearth has it now; one
    /// that is gone is said, and nothing opens.
    @Test func aLinkByNumberIsFoundOrSaidToBeGone() async {
        let core = FakeCore()
        let app = signedIn(core)
        core.pathsById = [45: "/Recordings/Meeting.mp4"]
        await app.openItem(45)
        #expect(app.route == .folder("/Recordings/Meeting.mp4") && app.notice == nil)
        app.routeOpened()
        await app.openItem(46)
        #expect(app.route == nil && app.notice == "File not found")
    }

    @Test func theIndexHearsOfTheStartSignInChangesAndListsReadAgain() async {
        let core = FakeCore()
        core.kept = account()
        core.restored = Restored(account: account(), offline: false)
        let events = CoreEvents()
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let heard = Box(0)
        app.filesChanged = { heard.value += 1 }
        // Making the model (before the first frame) tells nothing.
        #expect(heard.value == 0)
        let run = Task { await app.run() }
        try? await Task.sleep(for: .milliseconds(50))
        #expect(heard.value == 1)
        events.folderChanged(path: "/")
        try? await Task.sleep(for: .milliseconds(50))
        // Known problem (the test machine's swift lane, 2026-12-15, live-events):
        // 1, not 2, in the whole suite twice, while it passes 10 of 10 run
        // alone (suspected: the fixed 50 ms wait, with the stand-in suites'
        // live folders now redrawing on the main actor beside it);
        // docs/todo.md, "Test stability (later)".
        #expect(heard.value == 2)
        await app.files!.homePlace(.recent).refresh()
        #expect(heard.value == 3)
        run.cancel()
    }
}

/// Waits (two seconds at most) for `done`.
private func until(_ done: () async -> Bool) async {
    for _ in 0..<200 {
        if await done() { return }
        try? await Task.sleep(for: .milliseconds(10))
    }
}

/// A clock the test moves.
final class Clock: @unchecked Sendable {
    private let lock = NSLock()
    private var date: Date
    init(_ date: Date) { self.date = date }
    var now: @Sendable () -> Date { { self.lock.withLock { self.date } } }
    func advance(_ seconds: TimeInterval) { lock.withLock { date += seconds } }
}

/// Counts from any thread.
final class Counter: @unchecked Sendable {
    private let lock = NSLock()
    private var n = 0
    var value: Int { lock.withLock { n } }
    func add() { lock.withLock { n += 1 } }
}

/// The system's store in memory: each item's domain, by identifier.
private actor MemorySpotlightStore: SearchableStore {
    private(set) var items: [String: String] = [:]

    func add(_ id: String, domain: String) { items[id] = domain }

    func index(_ files: [IndexedFile], domain: String) async throws {
        for f in files { items[f.identifier] = domain }
    }

    func delete(identifiers: [String]) async throws {
        for id in identifiers { items[id] = nil }
    }

    func delete(domains: [String]) async throws {
        items = items.filter { !domains.contains($0.value) }
    }
}

struct FilesDomainIndexTests {
    /// Sign-out clears the files' items and leaves the notes' (and any
    /// other domain's) in the system's search.
    @Test func aClearRemovesTheFilesDomainOnly() async throws {
        let store = MemorySpotlightStore()
        await store.add("note:7", domain: "com.danvics.hearth.notes")
        let index = FilesDomainIndex(store: store)
        let files = SearchIndexPlan.files(recent: [entry("/a.txt"), entry("/b.txt")], favourites: [], thumbnails: [:], limit: 10)
        try await index.put(files)
        #expect(await store.items[link("/a.txt")] == FilesDomainIndex.domain)
        try await index.remove([link("/b.txt")])
        #expect(await store.items[link("/b.txt")] == nil)
        try await index.removeAll()
        #expect(await store.items == ["note:7": "com.danvics.hearth.notes"])
    }
}
