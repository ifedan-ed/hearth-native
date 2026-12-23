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

    /// Repeated runs share the stand-in's page. The view must receive this
    /// run's web edit, even when the page already holds earlier edits.
    private func appendOnWeb(_ text: String, to session: NoteSession) async throws {
        var seen: [NoteSplice] = []
        session.applyRemote = { seen += $0 }
        defer { session.applyRemote = nil }
        try await Task.sleep(for: .seconds(1))
        var r = URLRequest(url: URL(string: standin! + "/standin/notes/web-edit")!)
        r.httpMethod = "POST"
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        r.httpBody = try JSONEncoder().encode(["page": session.id, "append": text])
        let (_, response) = try await URLSession.shared.data(for: r)
        let status = (response as? HTTPURLResponse)?.statusCode
        try #require(status == 200)
        try await eventually { session.lines.contains { $0.plain == text } }
        #expect(seen.flatMap(\.insert).contains { $0.plain == text })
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
        let stamp = UUID().uuidString
        let tea = "Tea \(stamp)"
        session.edit(at: session.lines.count, remove: 0, insert: [.make(.task, runs: [.plain(tea)], depth: 1)])
        #expect(session.lines.last?.plain == tea)

        // Another person types on the web: it reaches the open page.
        try await appendOnWeb("From the web \(stamp)", to: session)
        #expect(session.lines.contains { $0.plain == tea })
        #expect(session.close() == false)
        await pageRun.value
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
        let before = session.lines.map(\.plain)
        let stamp = UUID().uuidString
        let mine = "Mine to undo \(stamp)"
        let theirs = "Theirs to keep \(stamp)"
        session.edit(at: before.count, remove: 0, insert: [.make(.task, runs: [.plain(mine)], depth: 1)])
        #expect(session.canUndo)
        #expect(session.lines.map(\.plain) == before + [mine])

        try await appendOnWeb(theirs, to: session)
        let together = session.lines.map(\.plain)
        #expect(together.count == before.count + 2)
        #expect(together.contains(mine))

        #expect(session.undo() != nil)
        #expect(session.lines.map(\.plain) == before + [theirs])
        #expect(session.lines.map(\.plain) == session.editor.lines().map(\.plain))
        #expect(!session.canUndo && session.canRedo)
        #expect(session.undo() == nil)
        #expect(session.redo() != nil)
        #expect(session.lines.map(\.plain) == together)
        #expect(session.canUndo && !session.canRedo)
        // What is shown is what the core holds.
        #expect(session.lines.map(\.plain) == session.editor.lines().map(\.plain))
        session.close()
        await pageRun.value
    }

    /// A diary made, today's page written in and headed by its date, and
    /// the day marked in its month.
    @Test func aDiaryIsMadeAndWrittenIn() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.signIn.login = "demo"
        app.signIn.password = "demo"
        await app.signIn.submitCredentials()
        let notes = try #require(app.notes)
        await notes.refresh()
        #expect(notes.canMakeDiary)
        let scope = try #require(await notes.createNotebook("Diary \(UUID().uuidString.prefix(8))", diary: true))
        notes.show(scope)
        #expect(notes.showsDiary && !notes.canMakeDiary)
        // The heading is asked of the zone the refresh read.
        await notes.refresh()
        let today = notes.diary.todayNow()
        let id = try #require(await notes.openToday())
        #expect(notes.diary.written(today.month) == [today.day])
        let session = try notes.open(id)
        #expect(session.title == today.description)
        #expect(session.heading == DiaryCalendar(locale: notes.format.locale).written(today))
        #expect(await notes.openToday() == id, "a day has one page")
        session.close()
        // The stand-in is shared by every test: the diary goes again.
        let book = try #require(notes.diary(of: scope))
        await notes.delete(NoteFolder(kind: .notebook, id: book.id, name: book.name))
        #expect(notes.canMakeDiary)
    }
}
