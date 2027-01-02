// Notes' logic below the views: the lists and their groups, search, a
// page's lines kept in step with the core, what Return and the format
// sheet do to lines, list markers, tables, and drawings' stroke ids;
// notebooks and sections made, renamed, moved and deleted.

import Foundation
import HearthCore
@testable import HearthKit
import Observation
import Testing

@MainActor
struct NotesListTests {
    @Test func rowsAreGroupedInTheCoresOrder() {
        let rows = [
            noteRow("a", .pinned, pinned: true), noteRow("b", .today), noteRow("c", .today),
            noteRow("d", .previous7), noteRow("e", .month(month: 10)), noteRow("f", .year(year: 2024)),
        ]
        let format = NoteFormat(locale: Locale(identifier: "en_US"), timeZone: TimeZone(identifier: "UTC")!)
        let groups = NotesModel.grouped(rows, format)
        #expect(groups.map(\.title) == ["Pinned", "Today", "Previous 7 Days", "October", "2024"])
        #expect(groups[1].rows.map(\.id) == ["b", "c"])
    }

    @Test func aListIsDrawnFromTheDeviceAndCounted() {
        let core = FakeCore()
        core.noteRows[.all] = [noteRow("a", .today), noteRow("b", .previous30)]
        core.noteRows[.section(7)] = [noteRow("b", .previous30)]
        core.noteBooks = [NoteBookInfo(id: 1, name: "Personal", color: "", shared: false, canEdit: true,
                                       sections: [NoteSectionInfo(id: 7, name: "Travel", color: "")])]
        let model = NotesModel(core: core)
        model.show(.all)
        #expect(model.count == 2)
        #expect(model.groups.map(\.title) == ["Today", "Previous 30 Days"])
        #expect(model.showsSection)
        model.show(.section(7))
        #expect(model.count == 1)
        #expect(model.title(of: .section(7)) == "Travel")
        #expect(model.title(of: .notebook(1)) == "Personal")
        #expect(model.title(of: .all) == "All Notes")
        #expect(!model.showsSection)
    }

    @Test func aLongListReadsMoreWhenItsEndShows() {
        let core = FakeCore()
        core.noteRows[.all] = (0..<450).map { noteRow("p\($0)", .today) }
        let model = NotesModel(core: core)
        model.show(.all)
        #expect(model.groups.first?.rows.count == Int(NotesModel.pageSize))
        model.more()
        model.more()
        #expect(model.groups.first?.rows.count == 450)
        let reads = core.listReads
        model.more()
        #expect(core.listReads == reads)
    }

    @Test(.timeLimit(.minutes(1))) func pagingDuringADeleteFollowsTheDevice() async {
        let core = FakeCore()
        let size = Int(NotesModel.pageSize)
        let notes = (0..<(2 * size + 5)).map { noteRow("p\($0)", .today) }
        core.noteRows[.all] = notes
        let model = NotesModel(core: core)
        defer { model.stop() }
        model.show(.all)
        let (gate, open) = AsyncStream<Void>.makeStream()
        core.beforeNoteDeletion = { for await _ in gate { break } }
        let deleting = Task { await model.delete("p0") }
        await observed { model.count == notes.count - 1 }
        model.more()
        let first = model.groups.flatMap(\.rows)
        #expect(first.count > size)
        #expect(first == Array(notes.dropFirst().prefix(first.count)))
        open.finish()
        await deleting.value
        // The store changes again before the list gets the event.
        let current = [noteRow("new", .today)] + Array(notes.dropFirst())
        core.noteRows[.all] = current
        model.more()
        #expect(model.groups.flatMap(\.rows) == current)
        #expect(model.count == current.count)
    }

    @Test func deleteTakesTheRowAwayAtOnce() async {
        let core = FakeCore()
        core.noteRows[.all] = [noteRow("a", .today), noteRow("b", .today)]
        let model = NotesModel(core: core)
        model.show(.all)
        await model.delete("a")
        #expect(core.calls.contains("notes delete a"))
        #expect(model.groups.flatMap(\.rows).map(\.id) == ["b"])
        #expect(model.count == 1)
    }

    @Test func listsComingIntoViewAskHearthOnceWhileItsAnswerIsFresh() async {
        let core = FakeCore()
        let model = NotesModel(core: core)
        var now = ContinuousClock.now
        model.clock = { now }
        let asked = { core.calls.filter { $0 == "notes refresh" }.count }
        await model.refreshIfStale()
        await model.refreshIfStale()
        #expect(asked() == 1)
        // Pulled down: always asked.
        await model.refresh()
        #expect(asked() == 2)
        // Its answer grown old: asked again.
        now += NotesModel.fresh + .seconds(1)
        await model.refreshIfStale()
        #expect(asked() == 3)
        // Two asking at once make one request.
        async let a: Void = model.refresh()
        async let b: Void = model.refresh()
        _ = await (a, b)
        #expect(asked() == 4)
    }

    @Test func aNewNoteGoesIntoTheFolderShown() async {
        let core = FakeCore()
        let model = NotesModel(core: core)
        #expect(model.section(for: .all) == nil)
        if let book = model.books.first, let first = book.sections.first {
            #expect(model.section(for: .notebook(book.id)) == first.id)
            #expect(model.section(for: .section(first.id)) == first.id)
        }
        // A folder that is gone: the core's choice.
        #expect(model.section(for: .section(-99)) == nil)
    }

    @Test func pinAndMoveAreAskedOfTheCore() async {
        let core = FakeCore()
        let model = NotesModel(core: core)
        model.pin("a", true)
        await model.move("a", to: 9)
        #expect(core.calls == ["notes pin a true", "notes move a 9"])
    }

    @Test func searchShowsTheDevicesMatchesThenHearths() async {
        let core = FakeCore()
        core.noteFound = [noteRow("a", .today)]
        core.noteFoundOnHearth = [noteRow("a", .today), noteRow("z", .year(year: 2020))]
        let model = NotesModel(core: core)
        model.search("milk")
        #expect(model.found.map(\.id) == ["a"])
        await model.askHearth("milk")
        #expect(model.found.map(\.id) == ["a", "z"])
        model.search(" ")
        #expect(model.found.isEmpty)
    }

    @Test func theListFollowsTheCoresEvents() async throws {
        let core = FakeCore()
        let model = NotesModel(core: core)
        model.show(.all)
        #expect(model.count == 0)
        core.noteRows[.all] = [noteRow("a", .today)]
        core.notesObserver?.notesChanged()
        for _ in 0..<50 where model.count == 0 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(model.count == 1)
    }

    @Test func aNewNoteIsMadeOnTheDevice() async {
        let core = FakeCore()
        let model = NotesModel(core: core)
        let id = await model.newNote(quick: true)
        #expect(id == "local-1")
        #expect(core.calls == ["notes new - true"])
    }

    @Test func aCaptureIsHandedToTheCoreAndSent() async throws {
        let core = FakeCore()
        let model = NotesModel(core: core, now: { Date(timeIntervalSince1970: 1_794_441_600) })
        let picture = URL(fileURLWithPath: "/tmp/capture/Photo.jpg")
        let id = model.capture(NoteCapture(text: "Shelf brackets", pictures: [picture], transcript: ""))
        #expect(id == "local-1")
        let input = try #require(core.captures.first)
        #expect(input.text == "Shelf brackets" && input.pictures == ["/tmp/capture/Photo.jpg"] && input.voice == "")
        #expect(input.nowMs == 1_794_441_600_000)
        // Sent behind the save.
        for _ in 0..<50 where !core.calls.contains("notes send") { try await Task.sleep(for: .milliseconds(10)) }
        #expect(core.calls.contains("notes send"))
    }

    @Test func inboxRowsAreKnownBeforeAndAfterHearthMakesTheInbox() {
        let core = FakeCore()
        let model = NotesModel(core: core)
        var row = noteRow("a", .today)
        row.sectionId = 0
        #expect(model.inInbox(row))
        core.inboxSection = 9
        model.reload()
        row.sectionId = 9
        #expect(model.inInbox(row))
        row.sectionId = 1
        #expect(!model.inInbox(row))
    }

    @Test func sharedWordsSplitIntoWordsAndLinks() {
        let d = NoteCapture.shared(["Bread recipe", " https://example.org/bread ", "Bread recipe", "https://example.org/bread"])
        #expect(d.text == "Bread recipe")
        #expect(d.links == ["https://example.org/bread"])
        #expect(NoteCapture().isEmpty && !d.isEmpty)
        #expect(!NoteCapture.isAddress("see https://example.org"))
    }

    /// The share sheet's Note shown again after Files: its words and the
    /// pictures still on the device, those picked in it too.
    @Test func aNotesDraftIsKeptWhileFilesShows() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let (shared, taken, picked) = (dir.appendingPathComponent("1.jpg"), dir.appendingPathComponent("2.jpg"), dir.appendingPathComponent("3.jpg"))
        for file in [shared, taken, picked] { try Data("picture".utf8).write(to: file) }
        let held = CaptureDraft(NoteCapture(pictures: [shared, taken]), unread: 1)
        held.note.text = "Echo"
        held.add(picked)
        held.add(nil)
        try FileManager.default.removeItem(at: taken)
        held.dropMissing()
        #expect(held.note == NoteCapture(text: "Echo", pictures: [shared, picked]))
        #expect(held.unread == 2)
    }

    @Test func groupHeadingsAndTimesAreWritten() {
        let format = NoteFormat(locale: Locale(identifier: "en_US"), timeZone: TimeZone(identifier: "UTC")!)
        #expect(format.title(.month(month: 2)) == "February")
        // 2026-11-12, a Thursday.
        var row = noteRow("a", .previous30)
        row.updatedMs = 1_794_441_600_000 + 12 * 3_600_000
        row.stamp = .date
        #expect(format.stamp(row) == "11/12/26")
        row.stamp = .weekday
        #expect(format.stamp(row) == "Thursday")
        #expect(format.detail(row).snippet == "No additional text")
        row.snippet = "\nBread\nMilk"
        #expect(format.detail(row).snippet == "Bread")
        #expect(NoteFormat.count(1) == "1 Note")
        #expect(NoteFormat.count(6) == "6 Notes")
    }

    @Test func notesIsANativePlace() {
        let a = account(apps: ["files", "notes"])
        #expect(Navigation.hasNotes(a))
        #expect(Navigation.webPlaces(a).isEmpty)
    }
}

/// The system's search in memory.
@MainActor
final class MemoryIndex: NotesIndexer {
    var held: [String: String] = [:]
    var passes = 0
    func index(_ rows: [NoteRow]) {
        passes += 1
        for r in rows { held[r.id] = r.title }
    }
    func remove(_ ids: [String]) { ids.forEach { held[$0] = nil } }
    func removeAll() { held = [:] }
}

@MainActor
struct NotesIndexTests {
    @Test(.timeLimit(.minutes(1))) func spotlightFollowsTheDevicesNotes() async {
        let core = FakeCore()
        core.noteRows[.all] = (0..<1200).map { noteRow("p\($0)", .today) }
        let index = MemoryIndex()
        let model = NotesModel(core: core)
        model.indexInto(index)
        #expect(index.held.count == 1200)
        // Nothing changed: nothing handed over again.
        let passes = index.passes
        core.notesObserver?.notesChanged()
        // The list and the index are updated in the same main actor turn.
        await observed { model.count == 1200 }
        #expect(index.passes == passes)
        // One renamed, one gone: only those.
        var rows = core.noteRows[.all]!
        rows.removeLast()
        rows[0].title = "Renamed"
        rows[0].updatedMs = 5
        core.noteRows[.all] = rows
        core.notesObserver?.notesChanged()
        await observed { model.count == 1199 }
        #expect(index.held.count == 1199)
        #expect(index.held["p0"] == "Renamed")
        // Deleted here: out at once; signed out: all out.
        await model.delete("p1")
        #expect(index.held["p1"] == nil)
        model.stop()
        #expect(index.held.isEmpty)
    }

    /// An older event may arrive as delete yields to the core. Spotlight
    /// should still get other changes while the deleted note stays out.
    @Test(.timeLimit(.minutes(1))) func anEarlierListChangeCannotPutADeletingNoteBack() async {
        let core = FakeCore()
        core.noteRows[.all] = [noteRow("a", .today)]
        let index = MemoryIndex()
        let model = NotesModel(core: core)
        defer { model.stop() }
        model.show(.all)
        model.indexInto(index)
        #expect(index.held == ["a": "a"])
        let (gate, open) = AsyncStream<Void>.makeStream()
        core.beforeNoteDeletion = { for await _ in gate { break } }
        let deleting = Task { await model.delete("a") }
        await observed { model.count == 0 }
        #expect(index.held.isEmpty)
        core.noteRows[.all]?.append(noteRow("b", .today))
        core.notesObserver?.notesChanged()
        await observed { model.groups.flatMap(\.rows).contains { $0.id == "b" } }
        #expect(index.held == ["b": "b"])
        #expect(model.groups.flatMap(\.rows).map(\.id) == ["b"])
        #expect(model.count == 1)
        open.finish()
        await deleting.value
        #expect(index.held == ["b": "b"])
        // A genuine restore after the delete is visible again.
        core.noteRows[.all]?.append(noteRow("a", .today, title: "Restored"))
        core.notesObserver?.notesChanged()
        await observed { model.count == 2 }
        #expect(index.held == ["a": "Restored", "b": "b"])
    }

    /// A store failure can leave the row in place. Hearth's refusal
    /// can arrive after the row has already left the device.
    @Test(arguments: [false, true]) func aFailedDeleteFollowsTheDevice(removed: Bool) async {
        let core = FakeCore()
        core.noteRows[.all] = [noteRow("a", .today)]
        core.beforeNoteDeletion = { [weak core] in
            if removed {
                core?.noteRows = [:]
                throw CoreError.Refused(status: 403, code: "refused", message: "Refused")
            }
            throw CoreError.Internal(message: "Store unavailable")
        }
        let index = MemoryIndex()
        let model = NotesModel(core: core)
        defer { model.stop() }
        model.indexInto(index)
        await model.delete("a")
        #expect(model.notice != nil)
        #expect(index.held == (removed ? [:] : ["a": "a"]))
        #expect(model.groups.flatMap(\.rows).map(\.id) == (removed ? [] : ["a"]))
        #expect(model.count == (removed ? 0 : 1))
    }
}

@MainActor
struct NoteSessionTests {
    /// The list's model, kept for the test: it hands the core's events
    /// to the open page.
    private static var models: [NotesModel] = []

    private func page(_ lines: [NoteLine]) -> (FakeCore, FakeNoteEditor, NoteSession) {
        let core = FakeCore()
        let editor = FakeNoteEditor(id: "p1", title: "Groceries", lines: lines)
        core.noteEditors["p1"] = editor
        let model = NotesModel(core: core)
        Self.models.append(model)
        let session = try! model.open("p1")
        return (core, editor, session)
    }

    @Test func anEditIsSentAndKeptInStep() {
        let (_, editor, session) = page([.make(.paragraph, runs: [.plain("Milk")])])
        session.edit(at: 0, remove: 1, insert: [.make(.paragraph, runs: [.plain("Whole milk")])])
        #expect(editor.edits.count == 1)
        #expect(session.lines.map(\.plain) == ["Whole milk"])
    }

    /// The core's run ended while the page is open (a refusal): the page's
    /// work is started again, and it ends for good once the page is left.
    @Test func thePagesWorkIsStartedAgainWhileItIsOpen() async throws {
        let (_, editor, session) = page([.make(.paragraph, runs: [.plain("Milk")])])
        editor.refusals = 2
        let work = Task { await session.run(pause: .milliseconds(10)) }
        for _ in 0..<400 where editor.runs < 3 { try await Task.sleep(for: .milliseconds(5)) }
        #expect(editor.runs == 3, "started again after each of the two refusals")
        session.close()
        await work.value
        #expect(editor.runs == 3, "not started again once left")
    }

    @Test func theCoresCorrectionIsApplied() {
        let (_, editor, session) = page([.make(.bullet, runs: [.plain("a")], depth: 1)])
        // A list item three levels deep after a top one is evened out.
        let fixed = NoteLine.make(.bullet, runs: [.plain("b")], depth: 2)
        editor.correction = NoteSplice(at: 1, remove: 1, insert: [fixed])
        let fix = session.edit(at: 1, remove: 0, insert: [.make(.bullet, runs: [.plain("b")], depth: 3)])
        #expect(fix?.insert.first?.depth == 2)
        #expect(session.lines.map(\.depth) == [1, 2])
    }

    @Test func remoteChangesReachTheView() async throws {
        let (core, editor, session) = page([.make(.paragraph, runs: [.plain("Milk")])])
        var seen: [NoteSplice] = []
        session.applyRemote = { seen += $0 }
        editor.remote = [NoteSplice(at: 1, remove: 0, insert: [.make(.paragraph, runs: [.plain("Eggs")])])]
        editor.pageTitle = "Shopping"
        var title = ""
        session.titleChanged = { title = $0 }
        core.notesObserver?.noteChanged(id: "p1")
        for _ in 0..<50 where seen.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
        #expect(seen.count == 1)
        #expect(session.lines.map(\.plain) == ["Milk", "Eggs"])
        #expect(title == "Shopping")
    }

    @Test func aRemoteChangeOutOfStepReplacesEverything() async throws {
        let (core, editor, session) = page([.make(.paragraph, runs: [.plain("Milk")])])
        var seen: [NoteSplice] = []
        session.applyRemote = { seen += $0 }
        editor.pageLines = [.make(.paragraph, runs: [.plain("A")]), .make(.paragraph, runs: [.plain("B")])]
        editor.remote = [NoteSplice(at: 5, remove: 2, insert: [])]
        core.notesObserver?.noteChanged(id: "p1")
        for _ in 0..<50 where seen.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
        #expect(seen.first?.at == 0)
        #expect(seen.first?.remove == 1)
        #expect(session.lines.map(\.plain) == ["A", "B"])
    }

    @Test func aPageThatReachesHearthKeepsGettingItsChanges() async throws {
        let (core, editor, session) = page([.make(.paragraph)])
        core.notesObserver?.noteRenamed(from: "p1", to: "h-42")
        for _ in 0..<50 where session.id == "p1" { try await Task.sleep(for: .milliseconds(10)) }
        #expect(session.id == "h-42")
        var seen = 0
        session.applyRemote = { seen += $0.count }
        editor.remote = [NoteSplice(at: 0, remove: 1, insert: [.make(.paragraph, runs: [.plain("x")])])]
        core.notesObserver?.noteChanged(id: "h-42")
        for _ in 0..<50 where seen == 0 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(seen == 1)
    }

    @Test func theTitleIsSentOnlyWhenItChanges() {
        let (_, editor, session) = page([.make(.paragraph)])
        session.setTitle("Groceries")
        #expect(editor.pageTitle == "Groceries")
        session.setTitle("Shopping")
        #expect(editor.pageTitle == "Shopping")
        #expect(session.title == "Shopping")
    }

    /// The typing budget from a page opened as the app opens it: a key is
    /// measured from the view's "should change" to its "did change", and
    /// every forty make one line. A change with no key asked first (text
    /// inserted from code, which UIKit's delegate never hears of) is not
    /// measured: the gap that left the budget with no measurement.
    @Test func keysAreMeasuredFromAskedToHandled() {
        let core = FakeCore()
        core.noteEditors["p1"] = FakeNoteEditor(id: "p1", title: "Groceries", lines: [.make(.paragraph)])
        let seen = Box<[BudgetMeasurement]>([])
        let model = NotesModel(core: core, budgets: budgets(seen))
        Self.models.append(model)
        let session = try! model.open("p1")
        for _ in 0..<40 { session.keyHandled() }
        #expect(seen.value.isEmpty)
        for _ in 0..<39 {
            session.keyBegan()
            session.keyHandled()
        }
        #expect(seen.value.isEmpty)
        session.keyBegan()
        session.keyHandled()
        // A second "did change" for the same key is not a second key.
        session.keyHandled()
        #expect(seen.value.count == 1)
        guard case .noteTyping(let keys, let median, let p95)? = seen.value.first else {
            Issue.record("no typing measurement: \(seen.value)")
            return
        }
        #expect(keys == 40)
        #expect(median <= p95)
    }
}

struct NoteLinesTests {
    @Test func returnContinuesALineAsAppleNotesDoes() {
        let task = NoteLine.make(.task, runs: [.plain("Milk")], depth: 2, checked: true)
        let next = NoteLines.next(after: task)
        #expect(next.kind == .task && next.depth == 2 && !next.checked && next.runs.isEmpty && next.carry.isEmpty)
        #expect(NoteLines.next(after: .make(.heading, runs: [.plain("Plan")], level: 1)).kind == .paragraph)
        #expect(NoteLines.next(after: .make(.paragraph, quote: 1)).quote == 1)
    }

    @Test func returnOnAnEmptyItemLeavesTheList() {
        #expect(NoteLines.leaving(.make(.bullet, depth: 2))?.depth == 1)
        let out = NoteLines.leaving(.make(.task, depth: 1))
        #expect(out?.kind == .paragraph && out?.depth == 0)
        #expect(NoteLines.leaving(.make(.bullet, runs: [.plain("x")], depth: 1)) == nil)
        #expect(NoteLines.leaving(.make(.paragraph)) == nil)
    }

    @Test func listsToggleAndStylesSet() {
        let p = NoteLine.make(.paragraph, runs: [.plain("Milk")])
        let t = NoteLines.toggled(p, .checklist)
        #expect(t.kind == .task && t.depth == 1 && t.plain == "Milk")
        #expect(NoteLines.toggled(t, .checklist).kind == .paragraph)
        #expect(NoteLines.toggled(t, .numbered).kind == .numbered)
        let h = NoteLines.styled(t, .heading)
        #expect(h.kind == .heading && h.level == 2 && h.depth == 0)
        #expect(NoteTextStyle.of(h) == .heading)
        #expect(NoteLines.styled(h, .mono).kind == .code)
        // A picture keeps its kind.
        #expect(NoteLines.styled(.make(.image, src: "x.png"), .title).kind == .image)
    }

    @Test func onlyItemsIndent() {
        let item = NoteLine.make(.bullet, depth: 1)
        #expect(NoteLines.indented(item, by: 1)?.depth == 2)
        #expect(NoteLines.indented(item, by: -1) == nil)
        #expect(NoteLines.indented(.make(.paragraph), by: 1) == nil)
        #expect(NoteLines.indented(.make(.bullet, depth: NoteLines.maxDepth), by: 1) == nil)
    }

    @Test func markersNumberEachListAndLevel() {
        let lines: [NoteLine] = [
            .make(.numbered, depth: 1), .make(.numbered, depth: 1), .make(.numbered, depth: 2),
            .make(.numbered, depth: 2), .make(.numbered, depth: 1), .make(.bullet, depth: 1),
            .make(.paragraph), .make(.numbered, depth: 1), .make(.task, depth: 1),
        ]
        #expect(NoteLines.markers(lines) == ["1.", "2.", "1.", "2.", "3.", "•", nil, "1.", nil])
    }

    @Test func tablesGrowAndShrink() {
        var t = NoteLines.newTable()
        #expect(t.table.count == 2 && t.table[0].count == 2)
        t = NoteLines.addingRow(t)
        t = NoteLines.addingColumn(t, after: 0)
        #expect(t.table.count == 3 && t.table.allSatisfy { $0.count == 3 })
        t = NoteLines.table(t, row: 2, column: 1, text: "Oat")
        #expect(t.table[2][1].runs.map(\.text) == ["Oat"])
        #expect(NoteLines.removingRow(t, 0)?.table.count == 2)
        #expect(NoteLines.removingColumn(t, 2)?.table[0].count == 2)
        let one = NoteLine.make(.table, table: [[NoteCell(header: false, runs: [])]])
        #expect(NoteLines.removingRow(one, 0) == nil)
        #expect(NoteLines.removingColumn(one, 0) == nil)
    }

    /// A column's alignment stays with it: typing keeps it, a new row
    /// takes its columns', a new column has none, deleting a column moves
    /// the others' with them.
    @Test func tablesKeepTheirAlignment() {
        let cell = { (align: String) in NoteCell(header: false, runs: [], align: align) }
        var t = NoteLine.make(.table, table: [[cell("center"), cell("right")], [cell("center"), cell("right")]])
        t = NoteLines.table(t, row: 1, column: 1, text: "9.50")
        #expect(t.table[1][1].align == "right")
        t = NoteLines.addingRow(t)
        #expect(t.table[2].map(\.align) == ["center", "right"])
        t = NoteLines.addingColumn(t, after: 0)
        #expect(t.table.allSatisfy { $0.map(\.align) == ["center", "", "right"] })
        t = NoteLines.removingColumn(t, 0)!
        #expect(t.table.allSatisfy { $0.map(\.align) == ["", "right"] })
    }
}

struct InkBookTests {
    final class Counter: @unchecked Sendable {
        var n = 0
        func next() -> String {
            n += 1
            return String(format: "%012x", n)
        }
    }

    @Test func strokesKeepTheirIdsUntilTheyChange() {
        let counter = Counter()
        var book = InkBook(mint: { counter.next() })
        let a = CanvasStroke(key: InkBook.key(of: "abcdef012345"), fingerprint: 1)
        let b = CanvasStroke(key: InkBook.key(of: "0123456789ab"), fingerprint: 2)
        book.loaded([("abcdef012345", a), ("0123456789ab", b)])
        #expect(InkBook.key(of: "abcdef012345") == 0xabcdef01)
        // Unchanged: the same ids; nothing to send.
        let same = book.ids(for: [a, b])
        #expect(same == ["abcdef012345", "0123456789ab"])
        #expect(book.changes(same).added.isEmpty && book.changes(same).erased.isEmpty)
        // b cut by the eraser into two pieces (the same key, new shapes),
        // and a new stroke drawn: b erased, three added.
        let ids = book.ids(for: [a, CanvasStroke(key: b.key, fingerprint: 3), CanvasStroke(key: b.key, fingerprint: 4),
                                 CanvasStroke(key: 99, fingerprint: 5)])
        #expect(ids.first == "abcdef012345")
        #expect(Set(ids).count == 4)
        let c = book.changes(ids)
        #expect(c.added.count == 3)
        #expect(c.erased == ["0123456789ab"])
        // Asked again, the new strokes keep the ids they were given.
        #expect(book.ids(for: [a, CanvasStroke(key: 99, fingerprint: 5)]) == ["abcdef012345", ids[3]])
    }

    @Test func aPensPressureIsNeverTheFingersMark() {
        #expect(InkUnits.pressure(force: 2.08335) == 0.51)
        #expect(InkUnits.pressure(force: 0) == 0.05)
        #expect(InkUnits.pressure(force: 10) == 1)
        #expect(InkUnits.grownHeight(280, bottom: 100) == 280)
        #expect(InkUnits.grownHeight(280, bottom: 260) == 340)
    }

    @Test func budgetsReadAsLines() {
        #expect(BudgetMeasurement.notesList(rows: 200, .milliseconds(3)).line == "budget notes-list rows=200 ms=3.0")
        #expect(BudgetMeasurement.noteOpen(lines: 5, .milliseconds(12)).line == "budget note-open lines=5 ms=12.0")
        #expect(BudgetMeasurement.noteTyping(keys: 40, median: .milliseconds(2), p95: .milliseconds(4)).line
            == "budget note-typing keys=40 median-ms=2.0 p95-ms=4.0")
    }
}

@MainActor
struct NotesFoldersTests {
    /// Two notebooks of one's own (Personal: Notes, Travel; Work:
    /// Meetings) and one shared with the person, read only.
    private func model(_ core: FakeCore = FakeCore()) -> (NotesModel, FakeCore) {
        core.noteBooks = [
            NoteBookInfo(id: 1, name: "Personal", color: "", shared: false, canEdit: true, sections: [
                NoteSectionInfo(id: 11, name: "Notes", color: ""), NoteSectionInfo(id: 12, name: "Travel", color: ""),
            ]),
            NoteBookInfo(id: 2, name: "Work", color: "", shared: false, canEdit: true,
                         sections: [NoteSectionInfo(id: 21, name: "Meetings", color: "")]),
            NoteBookInfo(id: 3, name: "Family", color: "", shared: true, canEdit: false,
                         sections: [NoteSectionInfo(id: 31, name: "Plans", color: "")]),
        ]
        return (NotesModel(core: core), core)
    }

    /// The notebooks read again unchanged (every refresh does) are not
    /// set again: a set draws every view that reads them, the iPhone's
    /// Notes root under a note being opened among them.
    @Test func unchangedNotebooksAreNotSetAgain() {
        let (m, core) = model()
        m.reloadBooks()
        let changed = ChangeSeen()
        withObservationTracking { _ = m.books } onChange: { changed.set() }
        m.reloadBooks()
        #expect(!changed.value)
        core.noteBooks[1] = NoteBookInfo(id: 2, name: "Office", color: "", shared: false, canEdit: true,
                                         sections: [NoteSectionInfo(id: 21, name: "Meetings", color: "")])
        m.reloadBooks()
        #expect(changed.value)
        #expect(m.books[1].name == "Office")
    }

    /// The folders' counts are drawn again when the pages were read again
    /// (a note written in a list over them), not when only another list is
    /// shown.
    @Test func theFoldersCountsFollowThePages() {
        let (m, _) = model()
        let changed = ChangeSeen()
        withObservationTracking { _ = m.count(of: .section(21)) } onChange: { changed.set() }
        m.show(.all)
        #expect(!changed.value)
        m.reload()
        #expect(changed.value)
    }

    @Test func eachFolderAllowsWhatTheWebAllows() {
        let (m, _) = model()
        #expect(m.actions(notebook: 1) == FolderActions(newSection: true, rename: true, move: true, delete: true))
        #expect(m.actions(notebook: 3) == FolderActions(delete: true, leave: true))
        #expect(m.actions(section: 12) == FolderActions(rename: true, move: true, delete: true))
        // Alone in its notebook: nothing to move among.
        #expect(m.actions(section: 21) == FolderActions(rename: true, delete: true))
        #expect(m.actions(section: 31).isEmpty)
    }

    /// The default folder, Notes, and the Notes notebook holding it are
    /// never renamed or deleted (the core marks them fixed); moving and
    /// new sections stay.
    @Test func theDefaultFolderIsNeverRenamedOrDeleted() {
        let core = FakeCore()
        let (m, _) = model(core)
        core.noteBooks[0] = NoteBookInfo(id: 1, name: "Notes", color: "", shared: false, canEdit: true, sections: [
            NoteSectionInfo(id: 11, name: "Notes", color: "", fixed: true), NoteSectionInfo(id: 12, name: "Travel", color: ""),
        ], fixed: true)
        m.reloadBooks()
        #expect(m.actions(section: 11) == FolderActions(move: true))
        #expect(m.actions(section: 12) == FolderActions(rename: true, move: true, delete: true))
        #expect(m.actions(notebook: 1) == FolderActions(newSection: true, move: true))
    }

    @Test func placesAreFirstThenAfterEachSibling() {
        let (m, _) = model()
        let travel = NoteFolder(kind: .section, id: 12, name: "Travel")
        #expect(m.places(for: travel) == [
            FolderPlace(after: 0, name: "", current: false), FolderPlace(after: 11, name: "Notes", current: true),
        ])
        // Notebooks move among one's own (never past a shared one).
        let work = NoteFolder(kind: .notebook, id: 2, name: "Work")
        #expect(m.places(for: work).map(\.after) == [0, 1])
        #expect(m.places(for: work).last?.current == true)
    }

    @Test func changesAreAskedOfTheCore() async {
        let (m, core) = model()
        let travel = NoteFolder(kind: .section, id: 12, name: "Travel")
        #expect(await m.createNotebook("Garden") == .notebook(50))
        #expect(await m.createSection(in: 1, "Ideas") == .section(50))
        await m.rename(travel, to: "Trips")
        await m.move(travel, after: 0)
        await m.delete(NoteFolder(kind: .notebook, id: 2, name: "Work"))
        #expect(core.calls == ["notebook new Garden", "section new 1 Ideas", "section rename 12 Trips",
                               "section move 12 after 0", "notebook delete 2"])
    }

    @Test func aRefusalIsSaidOnce() async {
        let (m, core) = model()
        core.folderAnswer = .failure(.Refused(status: 409, code: "exists", message: "Something with this name is already there"))
        #expect(await m.createNotebook("Work") == nil)
        #expect(m.notice == "Something with this name is already there")
    }

    @Test func aPlaceholderFollowsHearthsIdAndADeletedFolderShowsAll() async throws {
        let (m, core) = model()
        m.show(.section(-3))
        #expect(m.current(.section(-3)) == .all, "not among the folders yet")
        core.noteBooks[0] = NoteBookInfo(id: 1, name: "Personal", color: "", shared: false, canEdit: true, sections: [
            NoteSectionInfo(id: 11, name: "Notes", color: ""), NoteSectionInfo(id: 77, name: "Japan", color: ""),
        ])
        core.notesObserver?.noteFolderMade(from: -3, to: 77)
        core.notesObserver?.notesChanged()
        for _ in 0..<100 where m.current(.section(-3)) != .section(77) {
            try await Task.sleep(for: .milliseconds(10))
        }
        #expect(m.current(.section(-3)) == .section(77))
        #expect(m.title(of: .section(-3)) == "Japan")
        // Travel is gone: a view still on it shows every note.
        #expect(m.current(.section(12)) == .all)
    }
}

@MainActor
struct NotesTagsTests {
    private func model() -> (NotesModel, FakeCore) {
        let core = FakeCore()
        core.noteTags = [NoteTagInfo(tag: "home", count: 2), NoteTagInfo(tag: "work", count: 1)]
        core.noteRows[.tag("home")] = [noteRow("a", .today), noteRow("b", .previous7)]
        return (NotesModel(core: core), core)
    }

    @Test func aTagsPagesAreAListLikeAnyOther() async {
        let (m, core) = model()
        #expect(m.tags.map(\.tag) == ["home", "work"])
        m.show(.tag("home"))
        await m.listOpened(.tag("home"))
        #expect(core.calls == ["tag load home", "notes refresh"])
        #expect(m.count == 2)
        #expect(m.count(of: .tag("Home")) == 2)
        #expect(m.title(of: .tag("home")) == "#home")
        #expect(m.showsSection)
        #expect(m.section(for: .tag("home")) == nil)
        #expect(!m.loadingTag)
    }

    /// Without Hearth the pages last known show with no word; a tag whose
    /// pages the device does not have says why.
    @Test func withoutHearthTheKnownPagesStand() async {
        let (m, core) = model()
        core.tagAnswer = .failure(.Offline)
        m.show(.tag("home"))
        await m.listOpened(.tag("home"))
        #expect(m.notice == nil)
        m.show(.tag("work"))
        await m.listOpened(.tag("work"))
        #expect(m.notice == "Not connected")
    }

    @Test func aRenameSaysWhatItTouchesAndItsListFollows() async {
        let (m, core) = model()
        #expect(m.renaming("home", to: "house") == "On 2 pages")
        #expect(m.renaming("home", to: "work") == "On 2 pages. #work is already on 1 page: they become one tag")
        m.show(.tag("home"))
        core.tagRenamed = .success(NoteTagRenamed(tag: "house", changed: 1, skipped: 1))
        core.noteTags = [NoteTagInfo(tag: "house", count: 1)]
        await m.rename(tag: "home", to: "house")
        #expect(m.notice == "1 page changed, 1 page kept #home")
        #expect(m.scope == .tag("house"))
        #expect(m.tags.map(\.tag) == ["house"])
        // And back again: the first name is its own once more.
        core.tagRenamed = .success(NoteTagRenamed(tag: "home", changed: 1, skipped: 0))
        await m.rename(tag: "house", to: "home")
        #expect(m.current(.tag("home")) == .tag("home"))
        #expect(m.current(.tag("house")) == .tag("home"))
    }

    @Test func aRenameWithoutHearthSaysSo() async {
        let (m, _) = model()
        m.show(.tag("home"))
        await m.rename(tag: "home", to: "house")
        #expect(m.notice == "Not connected")
        #expect(m.scope == .tag("home"))
    }

    @Test func anOpenNotesTagsArePutOnAndTakenOff() async throws {
        let (m, core) = model()
        let editor = FakeNoteEditor(id: "a", title: "A", lines: [.make(.paragraph, runs: [.plain("#home stay")])])
        editor.pageTags = ["home"]
        core.noteEditors["a"] = editor
        let note = try m.open("a")
        #expect(note.tags == ["home"])
        await m.add(tag: "food", to: note)
        #expect(note.tags == ["home", "food"])
        editor.tagTaken = NoteSplice(at: 0, remove: 1, insert: [.make(.paragraph, runs: [.plain("home stay")])])
        #expect(try note.remove(tag: "home") == editor.tagTaken)
        #expect(note.lines.map(\.plain) == ["home stay"])
        #expect(note.tags == ["food"])
        editor.tagsSent = .failure(.Refused(status: 403, code: "forbidden", message: "You may only read this"))
        await m.sendTags(of: note)
        #expect(m.notice == "You may only read this")
    }

    /// Typing reads the tags once it pauses.
    @Test(.timeLimit(.minutes(1))) func aTagTypedShowsAfterAPause() async throws {
        let (m, core) = model()
        let editor = FakeNoteEditor(id: "a", title: "A", lines: [.make(.paragraph)])
        core.noteEditors["a"] = editor
        let note = try m.open("a")
        editor.pageTags = ["new"]
        note.replace(0, with: .make(.paragraph, runs: [.plain("#new")]))
        #expect(note.tags.isEmpty)
        await observed { note.tags == ["new"] }
    }
}

/// A flag an observation's change sets (from any thread).
final class ChangeSeen: @unchecked Sendable {
    private let lock = NSLock()
    private var raised = false

    func set() { lock.withLock { raised = true } }
    var value: Bool { lock.withLock { raised } }
}
