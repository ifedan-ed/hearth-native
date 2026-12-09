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

// One test at a time: both open the stand-in's Groceries page, each with
// a core of its own in this one process (two cores with one page open at
// once crashed the test process; an app holds one core).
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
        // Groceries was changed 40 minutes before the stand-in started:
        // today, unless the day began since (a run just after midnight).
        let today = Calendar.current.startOfDay(for: Date()) < Date().addingTimeInterval(-40 * 60)
        #expect(notes.groups.first?.title == (today ? "Today" : "Previous 7 Days"))
        #expect(notes.books.map(\.name).contains("Personal"))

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
