// The Files models over a core in memory: places, search, actions,
// transfers, sharing and the background pump.

import Foundation
import HearthCore
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
import Testing
@testable import HearthKit

@MainActor
struct FilesModelTests {
    @Test func renameSelectsOnlyThePartBeforeAFileExtension() {
        func selected(_ name: String, dir: Bool = false) -> String {
            let file = entry("/" + name, dir: dir)
            return String(file.name[file.renameSelection])
        }
        #expect(selected("Contract.pdf") == "Contract")
        #expect(selected("one.two.txt") == "one.two")
        #expect(selected("Résumé 📄.pdf") == "Résumé 📄")
        #expect(selected("Plans.v2", dir: true) == "Plans.v2")
        for name in [".env", ".env.local", "README", "end.", ""] { #expect(selected(name) == name) }
    }

    @Test func sharedWithYouRowsSayWhoAndTheRole() {
        let core = FakeCore()
        core.lists[.sharedWithMe] = [
            ListEntry(entry: entry("", id: 9), owner: "Ada Lovelace", role: "edit", shareId: 501, atMs: 0),
        ]
        let files = FilesModel(core: core, budgets: budgets())
        let place = files.place(.sharedWithMe)
        let row = try! #require(place.row(at: 0))
        #expect(row.detail == "Ada Lovelace · Can edit")
        #expect(row.notPlaced && row.shareId == 501)
        #expect(files.place(.recent).isEmpty == false, "never read: not known, so not empty")
    }

    @Test func addToMyFilesPlacesAndReadsAgain() async {
        let core = FakeCore()
        let files = FilesModel(core: core, budgets: budgets())
        await files.addToMyFiles(PlaceRow(entry: entry("", id: 9), detail: nil, shareId: 501))
        #expect(core.calls.contains("place 501") && core.calls.contains("list sharedWithMe"))
    }

    @Test func searchShowsTheDeviceAtOnceThenHearth() async {
        let core = FakeCore()
        core.found = [entry("/Budget.xlsx")]
        core.lists[.search] = [
            ListEntry(entry: entry("/Budget.xlsx"), owner: "", role: "", shareId: 0, atMs: 0),
            ListEntry(entry: entry("/Old/Budget 2019.xlsx"), owner: "", role: "", shareId: 0, atMs: 0),
        ]
        let files = FilesModel(core: core, budgets: budgets())
        files.search.search("budg")
        #expect(files.search.here.map(\.name) == ["Budget.xlsx"])
        await files.search.askHearth("budg")
        #expect(files.search.hearth.map(\.path) == ["/Old/Budget 2019.xlsx"], "what the device showed is not repeated")
        files.search.search("")
        #expect(files.search.here.isEmpty && files.search.hearth.isEmpty)
    }

    @Test func actionsGoThroughTheCoreAndRefusalsShow() async {
        let core = FakeCore()
        let files = FilesModel(core: core, budgets: budgets())
        let doc = entry("/Docs/a.txt")
        await files.rename(doc, to: " b/c.txt ")
        await files.move(doc, into: "/Other")
        await files.move(entry("/Docs", dir: true), into: "/Docs/Inner")
        await files.setFavourite(doc, true)
        await files.keepOffline(doc, true)
        #expect(core.calls == ["rename /Docs/a.txt b-c.txt", "move /Docs/a.txt /Other", "favourite /Docs/a.txt true",
                               "keep /Docs/a.txt true", "catch up"])
        core.changeAnswer = .failure(.Refused(status: 409, code: "exists", message: "Taken already exists"))
        await files.delete(doc)
        #expect(files.notice == "Taken already exists")
        #expect(await files.open(FileEntry(id: 7, path: "/b.epub", parent: "/", name: "b.epub", isDir: false, size: 1,
                                           mtimeMs: 0, etag: "", mime: "application/epub+zip", favourite: false,
                                           shared: "", hasPreview: false, perms: 31, onDevice: .no)) == .book(fileId: 7, title: "b.epub"))
        // Office documents open in Hearth Office, PDFs on the PDF screen.
        #expect(await files.open(FileEntry(id: 8, path: "/r.docx", parent: "/", name: "r.docx", isDir: false, size: 1,
                                           mtimeMs: 0, etag: "", mime: "application/octet-stream", favourite: false,
                                           shared: "", hasPreview: false, perms: 31, onDevice: .no)) == .web(path: "/office/8", title: "r.docx"))
        let pdf = FileEntry(id: 9, path: "/p.pdf", parent: "/", name: "p.pdf", isDir: false, size: 1,
                            mtimeMs: 0, etag: "", mime: "application/pdf", favourite: false,
                            shared: "", hasPreview: false, perms: 31, onDevice: .no)
        #expect(await files.open(pdf) == .pdf(pdf))
        // Which rows the kept Office page readies the editor for.
        #expect(entry("/r.DOCX").isOffice && entry("/s.xlsx").isOffice)
        #expect(!entry("/p.pdf").isOffice && !entry("/Docs.docx", dir: true).isOffice)
    }

    /// Clear takes finished and failed transfers off the list (a failed
    /// one given up), never one under way or a conflict; a swipe one.
    @Test func finishedTransfersAreCleared() {
        let core = FakeCore()
        func info(_ id: Int64, _ state: TransferState) -> TransferInfo {
            TransferInfo(id: id, kind: .upload, remote: "/\(id)", name: "\(id)", size: 1, done: 0, state: state, error: "", purpose: "")
        }
        core.transferList = [info(1, .done), info(2, .failed), info(3, .queued), info(4, .conflict), info(5, .done)]
        let t = FilesModel(core: core, budgets: budgets()).transfers
        #expect(t.finished.map(\.id) == [1, 2, 5])
        t.clear(t.items[0])
        #expect(t.items.map(\.id) == [2, 3, 4, 5])
        t.clearFinished()
        #expect(t.items.map(\.id) == [3, 4])
        #expect(core.calls.contains("cancel 2") && !core.calls.contains("cancel 1"))
        t.reload()
        #expect(t.items.map(\.id) == [3, 4], "cleared ones stay off while the core still lists them")
        t.clear(t.items[0])
        #expect(t.items.count == 2, "one under way is not cleared")
    }

    /// Stopping a transfer tells the platform, whose task may still be
    /// sending it; a finished one taken off the list has none.
    @Test func stoppingATransferTellsThePlatform() {
        let core = FakeCore()
        core.transferList = [TransferState.queued, .failed, .conflict, .done].enumerated().map { n, state in
            TransferInfo(id: Int64(n), kind: .upload, remote: "/\(n)", name: "\(n)", size: 1, done: 0, state: state, error: "", purpose: "")
        }
        let t = FilesModel(core: core, budgets: budgets()).transfers
        var told = 0
        t.stopped = { told += 1 }
        let rows = t.items
        t.cancel(rows[0])
        t.clear(rows[1])
        t.resolve(rows[2], .discard)
        #expect(told == 3)
        t.clear(rows[3])
        #expect(told == 3)
        #expect(core.calls.filter { $0.hasPrefix("cancel") } == ["cancel 0", "cancel 1"])
    }

    /// A waiting upload says what it waits for, with no speed; once its
    /// bytes move again the row is read anew.
    @Test func aWaitingTransferSaysForWhat() {
        func row(_ error: String) -> TransferInfo {
            TransferInfo(id: 1, kind: .upload, remote: "/a", name: "a", size: 100, done: 0, state: .queued, error: error, purpose: "")
        }
        let core = FakeCore()
        core.transferList = [row("")]
        let t = FilesModel(core: core, budgets: budgets()).transfers
        t.progress(id: 1, done: 10, size: 100, perSecond: 5000)
        core.transferList = [row("Waiting for a connection")]
        t.reload()
        #expect(TransfersModel.words(t.items[0]) == "Waiting for a connection")
        #expect(t.speed(t.items[0]) == nil)
        core.transferList = [row("")]
        t.progress(id: 1, done: 20, size: 100, perSecond: 5000)
        #expect(TransfersModel.words(t.items[0]) == "Uploading")
    }

    @Test func transfersSayWhatHappened() {
        let core = FakeCore()
        core.transferList = [
            TransferInfo(id: 1, kind: .upload, remote: "/a.txt", name: "a.txt", size: 100, done: 50, state: .queued, error: "", purpose: ""),
            TransferInfo(id: 2, kind: .upload, remote: "/b.txt", name: "b.txt", size: 1, done: 0, state: .conflict, error: "changed", purpose: ""),
        ]
        core.pendingList = [PendingChange(n: 3, kind: "move", path: "/x.txt", target: "/Taken", refused: true, error: "Taken already exists")]
        let files = FilesModel(core: core, budgets: budgets())
        let t = files.transfers
        #expect(t.fraction(t.items[0]) == 0.5)
        t.progress(id: 1, done: 75, size: 100, perSecond: 0)
        #expect(t.fraction(t.items[0]) == 0.75)
        #expect(t.speed(t.items[0]) == nil, "no speed until there is one")
        t.progress(id: 1, done: 80, size: 100, perSecond: 2_100_000)
        let rate = ByteCountFormatter.string(fromByteCount: 2_100_000, countStyle: .file)
        #expect(t.speed(t.items[0]) == "\(rate)/s")
        #expect(!t.figures(t.items[0]).contains("/s"), "the speed apart from the bytes")
        #expect(TransfersModel.words(t.items[1]) == "Changed on Hearth")
        #expect(t.needsAttention && t.active == 2)
        #expect(TransfersModel.words(t.pending[0]) == "Move x.txt: Taken already exists")
        t.resolve(t.items[1], .keepBoth)
        #expect(core.calls.last == "resolve 2 keepBoth")
    }

    @Test func sharingOffersTheRolesTheItemAllows() async {
        let core = FakeCore()
        var readOnly = entry("/Docs", dir: true)
        readOnly.perms = 1 | 16
        let m = FilesModel(core: core, budgets: budgets()).sharing(readOnly)
        #expect(m.linkRoles == [.view, .upload])
        #expect(m.personRoles == [.view])
        await m.makeLink()
        #expect(m.links.count == 1 && m.people.isEmpty)
        await m.add(ShareRecipient(kind: .user, id: 3, name: "Ada", sub: "ada"), role: .view)
        #expect(m.people.map(\.withName) == ["Ada"])
        await m.setRole(m.people[0], .edit)
        #expect(m.people[0].role == .edit)
        await m.setExpiry(m.links[0], Date(timeIntervalSince1970: 1_795_861_805))
        #expect(core.calls.last == "link - 2026-11-28")
        // The day's last second, as Hearth keeps an end: the same day,
        // whatever the device's zone.
        await m.setExpiry(m.links[0], Date(timeIntervalSince1970: 1_795_910_399))
        #expect(core.calls.last == "link - 2026-11-28")
        await m.stop(m.links[0])
        #expect(m.links.isEmpty)
    }

    /// Several links to one item: all listed, a new one added beside them,
    /// and only the one deleted goes.
    @Test func anItemMayHaveSeveralLinks() async {
        let core = FakeCore()
        core.shares = [share(21, "link", .view), share(22, "link", .edit, "For Ada"), share(23, "user", .view, "Ben")]
        let m = FilesModel(core: core, budgets: budgets()).sharing(entry("/a.txt"))
        await m.load()
        #expect(m.links.map(\.id) == [21, 22])
        #expect(SharingModel.heading(m.links[1]) == "For Ada")
        await m.makeLink()
        #expect(m.links.map(\.id) == [21, 22, 9])
        await m.stop(m.links[0])
        #expect(m.links.map(\.id) == [22, 9] && m.people.map(\.withName) == ["Ben"])
    }

    /// Where the organisation asks a password of every link, the screen
    /// knows it once loaded and the link is made with the one typed.
    @Test func aLinkIsMadeWithItsPassword() async {
        let core = FakeCore()
        core.linkRulesAnswer = LinkRules(allowed: true, password: true)
        let m = FilesModel(core: core, budgets: budgets()).sharing(entry("/a.txt"))
        await m.load()
        #expect(m.rules.password && m.rules.allowed)
        await m.makeLink(password: "harbour")
        #expect(core.calls.last == "link harbour")
    }
}

/// A sender that records the steps it was given; `waiting` are its
/// tasks that moved no byte yet.
final class RecordingSender: StepSender, @unchecked Sendable {
    var sent: [StepRequest] = []
    var live: Set<String> = []
    var waiting: Set<String> = []
    var cancelled: Set<String> = []
    func send(_ step: StepRequest) { sent.append(step); live.insert(step.step) }
    func running() async -> Set<String> { live }
    func idle() async -> Set<String> { waiting.intersection(live) }
    func cancel(_ steps: Set<String>) async {
        cancelled.formUnion(steps.intersection(live))
        live.subtract(steps)
    }
}

@MainActor
struct StepPumpTests {
    func step(_ id: String, save: String = "", beginAtMs: Int64 = 0) -> TransferStep {
        TransferStep(step: id, transfer: 1, method: "PUT", url: "https://hearth.test/api/v1/files/content?path=%2Fa",
                     headers: [Header(name: "If-Match", value: "\"e\"")], bodyFile: save.isEmpty ? "/tmp/body" : "", saveTo: save,
                     beginAtMs: beginAtMs)
    }

    /// A step tried again carries its start time to the session, and the
    /// session's count of bytes sent goes to the core.
    @Test func aRetriedStepWaitsAndBytesSentAreTold() async {
        let core = FakeCore()
        core.steps = [step("now"), step("later", beginAtMs: 1_795_861_805_000)]
        let sender = RecordingSender()
        let pump = StepPump(core: core, sender: sender)
        await pump.pump()
        #expect(sender.sent[0].beginAt == nil)
        #expect(sender.sent[1].beginAt == Date(timeIntervalSince1970: 1_795_861_805))
        pump.sent(step: "now", bytes: 4096)
        #expect(core.stepsSent.map(\.1) == [4096])
    }

    /// In front nothing goes to the session (the core sends at once);
    /// behind, the steps go.
    @Test func inFrontNothingIsHandedOut() async {
        let core = FakeCore()
        core.steps = [step("a")]
        let sender = RecordingSender()
        let pump = StepPump(core: core, sender: sender)
        pump.setInFront(true)
        await pump.pump()
        await pump.finished(step: "x", status: 200, headers: [:], body: Data(), downloaded: nil, saveTo: nil)
        #expect(sender.sent.isEmpty)
        pump.setInFront(false)
        await pump.pump()
        #expect(sender.sent.map(\.step) == ["a"])
    }

    @Test func aWindowOfStepsAndAnswersBack() async {
        let core = FakeCore()
        core.steps = (1...Int(StepPump.window) + 2).map { step("s\($0)") }
        let sender = RecordingSender()
        let pump = StepPump(core: core, sender: sender)
        await pump.pump()
        #expect(sender.sent.count == Int(StepPump.window))
        #expect(sender.sent[0].request.value(forHTTPHeaderField: "If-Match") == "\"e\"")
        #expect(sender.sent[0].request.httpMethod == "PUT" && sender.sent[0].bodyFile?.path == "/tmp/body")
        await pump.finished(step: "s1", status: 200, headers: ["ETag": "\"x\""], body: Data(), downloaded: nil, saveTo: nil)
        #expect(core.stepsDone.map(\.0) == ["s1"])
        #expect(sender.sent.count == Int(StepPump.window) + 1, "one place freed, one more step")
    }

    @Test func aDownloadIsMovedBeforeTheCoreHears() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let tmp = dir.appendingPathComponent("system-tmp")
        try Data("bytes".utf8).write(to: tmp)
        let part = dir.appendingPathComponent("a.txt.part")
        let core = FakeCore()
        let pump = StepPump(core: core, sender: RecordingSender())
        await pump.finished(step: "d1", status: 200, headers: [:], body: Data(), downloaded: tmp, saveTo: part)
        #expect(try Data(contentsOf: part) == Data("bytes".utf8))
        #expect(core.stepsDone.first?.1 == 200)
    }

    /// Tasks still sending what the person stopped end, in the app's
    /// session and the share sheet's; those of steps still out go on.
    @Test func aStoppedTransfersTasksEnd() async {
        let core = FakeCore()
        core.stepsOut = ["wanted", "sharedWanted"]
        let app = RecordingSender(), share = RecordingSender()
        app.live = ["wanted", "stopped"]
        share.live = ["sharedWanted", "sharedStopped"]
        await StepPump(core: core, sender: app).withdraw(alongside: [share])
        #expect(app.cancelled == ["stopped"] && share.cancelled == ["sharedStopped"])
        #expect(core.lost.isEmpty)
    }

    @Test func stepsTheSenderLostGoBack() async {
        let core = FakeCore()
        core.stepsOut = ["gone", "live"]
        let sender = RecordingSender()
        sender.live = ["live"]
        await StepPump(core: core, sender: sender).reconcile()
        #expect(core.lost == ["gone"])
        #expect(sender.sent.isEmpty, "in front the core sends: nothing handed out")
    }

    /// Maintainer's upload stuck at nought (2026-12-11): a step handed to the
    /// session that the system has not started goes back to the core and
    /// its task is cancelled; a step moving bytes stays; a step running
    /// in the process's other session (the share extension's) is not
    /// lost, and one waiting there is taken back too.
    @Test func stepsNotStartedAreTakenBack() async {
        let core = FakeCore()
        core.stepsOut = ["held", "moving", "shared", "sharedHeld"]
        let app = RecordingSender()
        app.live = ["held", "moving"]
        app.waiting = ["held"]
        let share = RecordingSender()
        share.live = ["shared", "sharedHeld"]
        share.waiting = ["sharedHeld"]
        await StepPump(core: core, sender: app).reconcile(alongside: [share])
        #expect(Set(core.lost) == ["held", "sharedHeld"])
        #expect(app.cancelled == ["held"] && share.cancelled == ["sharedHeld"])
        #expect(app.live == ["moving"] && share.live == ["shared"])
    }

    @Test func anchorsRoundTrip() {
        for a: Int64 in [0, 1, 255, 1 << 40] {
            #expect(ProviderCatalog.anchor(ProviderCatalog.data(a)) == a)
        }
        #expect(ProviderCatalog.anchor(Data([1, 2])) == nil)
    }

    /// A sort picked is kept by the core and every folder is read again
    /// in it; Recent keeps its own; Home reads in Hearth's order.
    @Test func aSortIsKeptAndReadsAgain() {
        let core = FakeCore()
        core.rows["/"] = [entry("/a"), entry("/b")]
        let files = FilesModel(core: core, budgets: budgets())
        _ = files.root.entry(at: 0)
        let bySize = FileSort(key: .size, descending: true, foldersFirst: false)
        files.setSort(bySize, for: .myFiles)
        #expect(core.sorts[.files] == bySize && core.sorts[.recent] == nil)
        #expect(core.sortsAsked == [.byName, bySize], "the page read again in the new sort")
        files.setSort(FileSort(key: .name, descending: true, foldersFirst: true), for: .recent)
        #expect(files.sort(for: .myFiles) == bySize && files.sort(for: .recent).descending)
        #expect(files.sort(for: .favourites) == bySize, "every list but Recent")
    }

    /// Settings' Offline section: the bytes, Only on Wi-Fi, Remove all.
    @Test func offlineSettingsReadAndChange() {
        let core = FakeCore()
        core.copies = [2_000, 500]
        let offline = OfflineSettings(core: core)
        #expect(offline.used == 2_500 && !offline.wifiOnly)
        offline.setWifiOnly(true)
        #expect(core.wifiOnly && offline.wifiOnly)
        offline.removeAll()
        #expect(core.calls.contains("remove downloads") && offline.used == 0)
    }

    /// A link's other options: each changes alone, what is no number or no
    /// change is not sent, and its address is mailed.
    @Test func aLinksOptionsChangeOneByOne() async {
        let core = FakeCore()
        core.shares = [share(21, "link", .view)]
        let m = FilesModel(core: core, budgets: budgets()).sharing(entry("/a.txt"))
        await m.load()
        await m.setDownloadLimit(m.links[0], "5")
        await m.setHideDownload(m.links[0], true)
        await m.setLabel(m.links[0], " Printer ")
        #expect(m.links[0].downloadLimit == 5 && m.links[0].hideDownload && SharingModel.heading(m.links[0]) == "Printer")
        let sent = core.calls.count
        await m.setDownloadLimit(m.links[0], "many")
        await m.setDownloadLimit(m.links[0], "100001")
        await m.setDownloadLimit(m.links[0], "5")
        await m.setLabel(m.links[0], "Printer")
        #expect(core.calls.count == sent)
        await m.setDownloadLimit(m.links[0], "")
        #expect(m.links[0].downloadLimit == 0)
        #expect(await m.mail(m.links[0], to: "ada@example.org"))
        #expect(core.calls.last == "mail 21 ada@example.org")
    }
}
