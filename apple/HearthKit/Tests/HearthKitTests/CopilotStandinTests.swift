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
        let before = copilot.chats.count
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
        try await eventually { copilot.chats.count == before + 1 }
        #expect(seen.value.contains { if case .copilotUpdate = $0 { true } else { false } })

        // Answer again replaces the turn.
        copilot.again(turn.key)
        try await eventually { !copilot.writing }
        #expect(copilot.turns.count == 1)

        // Show steps is kept on Hearth.
        await copilot.setSteps(.listed)
        #expect(copilot.prefs.steps == .listed)
        await copilot.setSteps(.summary)

        // Deleted.
        await copilot.delete(chat)
        #expect(copilot.chat == nil)
        #expect(copilot.chats.count == before)
    }
}
