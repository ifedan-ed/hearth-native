// Notes' models over the real core, against the stand-in Hearth: the list
// grouped by date from the device after a refresh, a note opened with its
// lines, an edit sent, another person's edit on the web arriving at the
// open page, and the page closed.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
import HearthCore
import Testing
@testable import HearthKit

// One test at a time: both open the stand-in's Groceries page and the
// web edits each makes would arrive at the other's open page.
@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"), .serialized)
struct NotesStandinTests {
    /// Waits up to `seconds` for `condition`.
    private func eventually(_ seconds: Double = 15, _ condition: () -> Bool) async throws {
        for _ in 0..<Int(seconds * 20) where !condition() {
            try await Task.sleep(for: .milliseconds(50))
        }
        #expect(condition())
    }

    @Test func aNoteIsListedOpenedEditedAndFollowsTheWeb() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.signIn.login = "demo"
        app.signIn.password = "demo"
        await app.signIn.submitCredentials()
        let notes = try #require(app.notes)
        notes.show(.all)
        await notes.refresh()
        try await eventually { notes.groups.first?.rows.contains { $0.title == "Groceries" } ?? false }
        let first = try #require(notes.groups.first)
        let groceries = try #require(first.rows.first { $0.title == "Groceries" })
        #expect(groceries.group == .today || groceries.group == .previous7)
        #expect(first.title == (groceries.group == .today ? "Today" : "Previous 7 Days"))
        #expect(notes.books.map(\.name).contains("Personal"))

        // Check the headings across midnight in UTC−03:30. Use the edit
        // that arrived from Hearth, even if the stand-in started yesterday.
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = try #require(TimeZone(secondsFromGMT: -210 * 60))
        let format = NoteFormat(timeZone: calendar.timeZone)
        let changed = Date(timeIntervalSince1970: Double(groceries.updatedMs) / 1000)
        let midnight = try #require(calendar.dateInterval(of: .day, for: changed)?.end)
        func firstGroup(at date: Date) throws -> NotesGroup {
            let rows = try core.notesList(scope: .all, limit: NotesModel.pageSize, offset: 0,
                                          nowMs: NotesModel.ms(date), utcOffsetMin: format.utcOffsetMinutes(at: date))
            return try #require(NotesModel.grouped(rows, format).first)
        }
        let before = try firstGroup(at: midnight.addingTimeInterval(-0.001))
        #expect(before.title == "Today")
        #expect(before.rows.first?.id == groceries.id)
        #expect(before.rows.first?.group == .today)
        #expect(before.rows.first?.stamp == .time)
        let after = try firstGroup(at: midnight)
        #expect(after.title == "Previous 7 Days")
        #expect(after.rows.first?.id == groceries.id)
        #expect(after.rows.first?.group == .previous7)
        #expect(after.rows.first?.stamp == .weekday)

        // Never opened on this device: its lines come with the first sync
        // of the page's run, handed over as changes from elsewhere.
        let session = try notes.open("p-groceries")
        #expect(session.title == "Groceries")
        let pageRun = Task { await session.run() }
        defer { pageRun.cancel() }
        try await eventually { session.lines.first?.kind == .task }
        #expect(session.lines.first?.plain == "Bread")
        // An item added at the end, as Return and typing would.
        let count = session.lines.count
        session.edit(at: count, remove: 0, insert: [.make(.task, runs: [.plain("Tea")], depth: 1)])
        #expect(session.lines.last?.plain == "Tea")

        // Another person types on the web: it reaches the open page.
        var seen: [NoteSplice] = []
        session.applyRemote = { seen += $0 }
        try await Task.sleep(for: .seconds(1))
        var r = URLRequest(url: URL(string: standin! + "/standin/notes/web-edit")!)
        r.httpMethod = "POST"
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        r.httpBody = Data(#"{"page":"p-groceries","append":"From the web"}"#.utf8)
        _ = try await URLSession.shared.data(for: r)
        try await eventually { session.lines.contains { $0.plain == "From the web" } }
        #expect(!seen.isEmpty)
        #expect(session.lines.contains { $0.plain == "Tea" })
        #expect(session.close() == false)
    }

    /// Undo takes back the person's own step and never another's: a line
    /// added here, then a line added on the web, then Undo: the web's
    /// stays, the person's goes; Redo puts it back. The buttons' states
    /// follow.
    @Test func undoTakesBackOnlyThePersonsOwnSteps() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.signIn.login = "demo"
        app.signIn.password = "demo"
        await app.signIn.submitCredentials()
        let notes = try #require(app.notes)
        notes.show(.all)
        await notes.refresh()
        let session = try notes.open("p-groceries")
        let pageRun = Task { await session.run() }
        defer { pageRun.cancel() }
        try await eventually { session.lines.first?.kind == .task }
        #expect(!session.canUndo && !session.canRedo)
        let count = session.lines.count
        session.edit(at: count, remove: 0, insert: [.make(.task, runs: [.plain("Mine to undo")], depth: 1)])
        #expect(session.canUndo)

        var seen: [NoteSplice] = []
        session.applyRemote = { seen += $0 }
        try await Task.sleep(for: .seconds(1))
        var r = URLRequest(url: URL(string: standin! + "/standin/notes/web-edit")!)
        r.httpMethod = "POST"
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        r.httpBody = Data(#"{"page":"p-groceries","append":"Theirs to keep"}"#.utf8)
        _ = try await URLSession.shared.data(for: r)
        try await eventually { session.lines.contains { $0.plain == "Theirs to keep" } }

        #expect(session.undo() != nil)
        #expect(!session.lines.contains { $0.plain == "Mine to undo" })
        #expect(session.lines.contains { $0.plain == "Theirs to keep" })
        #expect(!session.canUndo && session.canRedo)
        #expect(session.undo() == nil)
        #expect(session.redo() != nil)
        #expect(session.lines.contains { $0.plain == "Mine to undo" })
        #expect(session.lines.contains { $0.plain == "Theirs to keep" })
        #expect(session.canUndo && !session.canRedo)
        // What is shown is what the core holds.
        #expect(session.lines.map(\.plain) == session.editor.lines().map(\.plain))
        session.close()
    }
}
