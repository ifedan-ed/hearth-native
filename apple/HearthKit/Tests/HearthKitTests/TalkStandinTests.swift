// Hearth Talk's models over the real core's Talk (CoreTalk), against the
// stand-in Hearth: the list from Hearth, a chat, a send answered by Ben.

import Foundation
import HearthCore
import Testing
@testable import HearthKit
@testable import TalkKit

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct TalkStandinTests {
    @Test func demoTalksWithBen() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let app = TalkAppModel(core: core, coreEvents: events.stream) { _ in
            let talk = try CoreTalk(core: core) { events.signedOut() }
            return (talk, talk.events)
        }
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.session.signIn.login = "demo"
        app.session.signIn.password = "demo"
        await app.session.signIn.submitCredentials()
        try #require(app.talk != nil)
        await app.openTalk()
        // In the foreground: the live stream (Ben's answers arrive on it).
        app.talk?.start()
        defer { app.talk?.stop() }
        #expect(app.keyState == .ready)
        await app.list?.refresh()
        let list = try #require(app.list)
        let ben = try #require((list.pinned + list.rows).first { $0.chat.name == "Ben Okafor" }?.chat)
        #expect(ben.unread == 1)
        let chat = try #require(app.open(chat: ben.id))
        await chat.opened()
        chat.draft = "Hello Ben"
        chat.send()
        // Ben's answer comes through Hearth's event stream: up to 15 s.
        let answered = { chat.items.contains { if case .message(let m) = $0 { m.message.summary == "Got it: Hello Ben" } else { false } } }
        for _ in 0..<150 where !answered() { try await Task.sleep(for: .milliseconds(100)) }
        #expect(answered())
    }
}
