// The Copilot's model over the real core, against the stand-in Hearth's
// chats and its scripted answer (core/crates/standin/src/copilot.rs): the
// list from the device, a question streamed with its live line, the
// answer settled with its source and its page, Answer again, Show steps
// kept, a chat deleted.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
import HearthCore
import Testing
@testable import HearthKit

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct CopilotStandinTests {
    /// Waits up to `seconds` for `condition`.
    private func eventually(_ seconds: Double = 20, _ condition: () -> Bool) async throws {
        for _ in 0..<Int(seconds * 50) where !condition() {
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(condition())
    }

    @Test func aQuestionStreamsSettlesAndIsKept() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let seen = Box<[BudgetMeasurement]>([])
        let app = AppModel(core: core, events: events.stream, budgets: budgets(seen), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.signIn.login = "demo"
        app.signIn.password = "demo"
        await app.signIn.submitCredentials()
        let copilot = try #require(app.copilot)

        // Hearth's chats arrive behind the device's (empty) first read.
        await copilot.refresh()
        #expect(copilot.chats.count >= 3)
        #expect(seen.value.contains { if case .copilotList = $0 { true } else { false } })

        // A question in a new chat: the line follows the steps, the answer
        // replaces it, and the chat is Hearth's when it ends.
        // Slow enough that each running step is seen by the 20 ms looks
        // below (the core hands over only the latest state), as the
        // emulator flow sets it.
        var slow = URLRequest(url: URL(string: standin! + "/standin/copilot")!)
        slow.httpMethod = "POST"
        slow.setValue("application/json", forHTTPHeaderField: "Content-Type")
        slow.httpBody = Data(#"{"delay_ms":120}"#.utf8)
        _ = try await URLSession.shared.data(for: slow)
        defer {
            var fast = URLRequest(url: URL(string: standin! + "/standin/copilot")!)
            fast.httpMethod = "POST"
            fast.setValue("application/json", forHTTPHeaderField: "Content-Type")
            fast.httpBody = Data(#"{"delay_ms":25}"#.utf8)
            URLSession.shared.dataTask(with: fast).resume()
        }
        copilot.newChat()
        copilot.send("Make a page that counts")
        var lines: [String] = []
        try await eventually {
            if let w = copilot.turns.last?.working, lines.last != w { lines.append(w) }
            return !copilot.writing
        }
        #expect(lines.contains { $0.hasPrefix("Searching") || $0.hasPrefix("Reading") }, "the line showed the steps: \(lines)")
        let chat = try #require(copilot.chat)
        #expect(chat > 0)
        // Each streamed update counted (the view's Jump to latest reads it).
        #expect(copilot.updates >= lines.count)
        let turn = try #require(copilot.turns.last)
        #expect(!turn.live)
        var cited: [CopilotSource] = []
        var pageKey: String?
        for p in turn.parts {
            if case .answer(_, _, let c, _) = p { cited += c }
            if case .card(let card) = p, card.kind == .page { pageKey = card.key }
        }
        #expect(cited.map(\.title) == ["Welcome.txt"])
        #expect(cited.first?.link == "/files/all/Welcome.txt")
        // The Summary never shows the failed web search.
        let titles = turn.summary.compactMap { r -> String? in
            if case .step(_, let title, _, _) = r { title } else { nil }
        }
        #expect(!titles.isEmpty)
        #expect(!titles.contains { $0.localizedCaseInsensitiveContains("web") })
        // The page: a string, fetched with the session.
        let html = await copilot.page(try #require(pageKey))
        #expect(html?.contains("<") == true)
        try await eventually { copilot.chats.contains { $0.id == chat } }
        #expect(seen.value.contains { if case .copilotUpdate = $0 { true } else { false } })

        // Answer again replaces the turn.
        copilot.again(turn.key)
        try await eventually { !copilot.writing }
        #expect(copilot.turns.count == 1)

        // Show steps is kept on Hearth.
        await copilot.setSteps(.listed)
        #expect(copilot.prefs.steps == .listed)
        await copilot.setSteps(.summary)

        // Deleted: out of the list at once, Undo brings it back; deleted
        // again, it goes from Hearth when the app leaves. (By the chat's
        // id: the other tests of this suite add chats to the same
        // stand-in meanwhile.)
        copilot.delete(chat)
        #expect(copilot.chat == nil)
        #expect(!copilot.chats.contains { $0.id == chat })
        #expect(copilot.banner?.undo == chat)
        copilot.undoDelete(chat)
        #expect(copilot.chats.contains { $0.id == chat })
        copilot.delete(chat)
        await copilot.deletePending()
        await copilot.refresh()
        #expect(!copilot.chats.contains { $0.id == chat })
    }

    /// Signed in as demo, the Copilot model there.
    private func signedIn() async throws -> (AppModel, CopilotModel, Task<Void, Never>) {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        app.signIn.login = "demo"
        app.signIn.password = "demo"
        await app.signIn.submitCredentials()
        return (app, try #require(app.copilot), run)
    }

    /// A photo taken and a scan's two pages attach as pictures, as a picked
    /// photo does (the same upload), the scan's in order under Scan's
    /// names; the camera's and the scanner's folders are gone after, and
    /// the question carries all three.
    @Test func aPhotoTakenAndAScanAttachAsPictures() async throws {
        let (_, copilot, run) = try await signedIn()
        defer { run.cancel() }
        let jpeg = Data([0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0xFF, 0xD9])
        func folder(_ names: [String]) throws -> [URL] {
            let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            return try names.map {
                let f = dir.appendingPathComponent($0)
                try jpeg.write(to: f)
                return f
            }
        }
        copilot.newChat()
        let photo = try folder(["Photo 2026-12-10 09.30.12.jpg"])[0]
        await copilot.upload(taken: photo)
        let pages = try folder(["page-1.jpg", "page-2.jpg"])
        await copilot.upload(scan: pages, name: "Scan 2026-12-10 09.31")
        #expect(copilot.attached.map(\.name) == [
            "Photo 2026-12-10 09.30.12.jpg", "Scan 2026-12-10 09.31 - 1.jpg", "Scan 2026-12-10 09.31 - 2.jpg",
        ])
        #expect(copilot.attached.allSatisfy { $0.kind == "picture" })
        #expect(copilot.uploading.isEmpty)
        #expect(!FileManager.default.fileExists(atPath: photo.deletingLastPathComponent().path))
        #expect(!FileManager.default.fileExists(atPath: pages[0].deletingLastPathComponent().path))

        copilot.send("What is in these?")
        #expect(copilot.attached.isEmpty)
        try await eventually { !copilot.writing && (copilot.chat ?? 0) > 0 }
        #expect(copilot.turns.last?.attachments.count == 3)
    }

    /// A chat whose read failed (Hearth restarting) shows nothing and
    /// says why; a tap on it again reads it again (it was a dead end: the
    /// chat counted as open), and the notice goes once that read succeeds
    /// (it outlived the retry).
    @Test func aChatWhoseReadFailedIsReadAgainOnATap() async throws {
        let (_, copilot, run) = try await signedIn()
        defer { run.cancel() }
        await copilot.refresh()
        let id = try #require(copilot.chats.first?.id)
        var down = URLRequest(url: URL(string: standin! + "/standin/copilot")!)
        down.httpMethod = "POST"
        down.setValue("application/json", forHTTPHeaderField: "Content-Type")
        down.httpBody = Data(#"{"unavailable":1}"#.utf8)
        _ = try await URLSession.shared.data(for: down)
        await copilot.open(id)
        #expect(copilot.chat == id)
        #expect(copilot.turns.isEmpty)
        #expect(copilot.notice != nil)
        await copilot.open(id)
        #expect(!copilot.turns.isEmpty)
        #expect(copilot.notice == nil)
    }

    /// Edit, answer again, the arrows between versions and answers, a
    /// branch from an earlier answer, a question queued while one is
    /// answered: as the web does them.
    @Test func versionsBranchesAndTheQueue() async throws {
        let (_, copilot, run) = try await signedIn()
        defer { run.cancel() }
        copilot.newChat()
        copilot.send("One")
        // Asked while One is answered: it waits, then goes.
        copilot.send("Two")
        #expect(copilot.queued == "Two")
        try await eventually { copilot.turns.count == 2 && !copilot.writing && copilot.queued == nil }
        let first = copilot.turns[0].key
        let second = copilot.turns[1].key

        copilot.edit(second, "Two, again")
        try await eventually { !copilot.writing && copilot.turns.last?.question == "Two, again" }
        let v = try #require(copilot.turns[1].versions)
        #expect(v.at == 2 && v.of == 2 && v.prev == second)
        await copilot.show(message: v.prev)
        #expect(copilot.turns[1].question == "Two")

        copilot.again(first, model: "small")
        try await eventually { !copilot.writing && copilot.turns.count == 1 }
        let a = try #require(copilot.turns[0].answers)
        #expect(a.of == 2)
        await copilot.show(run: a.prev)
        #expect(copilot.turns.count == 2)

        copilot.branch(from: first)
        #expect(copilot.branching == first)
        copilot.send("Other")
        #expect(copilot.branching == nil)
        try await eventually { !copilot.writing && copilot.turns.last?.question == "Other" }
        #expect(copilot.turns.count == 2)
        #expect(copilot.turns[1].versions?.of == 3)
    }

    /// The history: rename, pin, a folder that is a project, move, share,
    /// search, archive; an answer saved; a proposal confirmed.
    @Test func historyFoldersSharingAndSaving() async throws {
        let (_, copilot, run) = try await signedIn()
        defer { run.cancel() }
        copilot.newChat()
        copilot.send("Where are the harbour plans?")
        try await eventually { !copilot.writing && (copilot.chat ?? 0) > 0 }
        let chat = try #require(copilot.chat)
        await copilot.rename(chat, to: "Plans")
        #expect(copilot.title == "Plans")
        await copilot.pin(chat, true)
        #expect(copilot.pinned.contains { $0.id == chat })
        await copilot.addFolder("Garden")
        let garden = try #require(copilot.folders.first { $0.name == "Garden" })
        #expect(await copilot.setProject(garden.id, instructions: "Use metric units", files: []))
        #expect(copilot.folders.first?.instructions == "Use metric units")
        await copilot.move(chat, to: garden.id)
        #expect(copilot.chats(in: garden.id).map(\.id) == [chat])
        let link = try #require(await copilot.share(chat))
        #expect(link.contains("/copilot/shared/"))
        let found = await copilot.search("harbour")
        #expect(found.first?.chat.id == chat)
        #expect(CopilotSnippet.runs("Where are the <<harbour>> plans?").map { $0.marked } == [false, true, false])

        let turn = try #require(copilot.turns.last)
        let saved = await copilot.saveAnswer(run: turn.run, format: "docx")
        #expect(saved?.path.hasSuffix(".docx") == true)
        #expect(copilot.banner?.link?.hasPrefix("/files/all/") == true)

        copilot.send("Mail Sam the plan")
        try await eventually { !copilot.writing }
        let last = try #require(copilot.turns.last)
        var proposal: CopilotProposal?
        for p in last.parts { if case .proposal(let x) = p { proposal = x } }
        let p = try #require(proposal)
        #expect(p.state == "pending")
        copilot.decide(last.key, action: p.id, yes: true)
        try await eventually { !copilot.writing }
        var state = ""
        for part in copilot.turns.last?.parts ?? [] { if case .proposal(let x) = part { state = x.state } }
        #expect(state == "done")

        await copilot.archive(chat, true)
        #expect(copilot.chat == nil)
        #expect(!copilot.chats.contains { $0.id == chat })
        #expect(await copilot.search("", archived: true).first?.chat.id == chat)
        await copilot.removeFolder(garden.id)
        #expect(copilot.folders.isEmpty)
    }
}
