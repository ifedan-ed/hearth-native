// Hearth Talk's models over the real core's Talk (CoreTalk), against the
// stand-in Hearth: the list from Hearth, a chat, a send answered by Ben.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
import HearthCore
import Testing
@testable import HearthKit
@testable import TalkKit

@MainActor
@Suite(.serialized, .enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct TalkStandinTests {
    @Test func demoTalksWithBen() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let app = TalkAppModel(core: core, coreEvents: events.stream) { _ in
            let talk = try CoreTalk(core: core, emojiNames: { _ in "" })
            return (talk, talk.events)
        }
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.session.signIn.login = "demo"
        app.session.signIn.password = "demo"
        await app.session.signIn.submitCredentials()
        try #require(app.talk != nil, "not signed in: \(app.session.signIn.error ?? "no word why")")
        await app.openTalk()
        #expect(app.keyState == .ready)
        await app.list?.refresh()
        let list = try #require(app.list)
        let ben = try #require((list.pinned + list.rows).first { $0.chat.name == "Ben Okafor" }?.chat)
        // Both tests use Ben's chat. Check this read before either reply.
        #expect(ben.unread == 1)
        let chat = try #require(app.open(chat: ben.id))
        await chat.opened()
        let talk = try #require(app.talk)
        #expect(try talk.room(id: ben.id)?.unread == 1)
        let last = try #require(chat.items.last)
        let seq = try #require(last.visibleSequence(height: 60, exposed: 60, viewport: 480))
        chat.showing(seq)
        await chat.receipt.task?.value
        try await talk.syncRooms()
        #expect(try talk.room(id: ben.id)?.unread == 0)
        // Only now start the stream and send. Neither an event nor a
        // reply can have supplied the explicit receipt checked above.
        talk.start()
        defer { talk.stop() }
        chat.draft = "Hello Ben"
        chat.send()
        // Ben's answer comes through Hearth's event stream: up to 15 s.
        let answered = { chat.items.contains { if case .message(let m) = $0 { m.message.summary == "Got it: Hello Ben" } else { false } } }
        for _ in 0..<150 where !answered() { try await Task.sleep(for: .milliseconds(100)) }
        #expect(answered())
    }

    /// Ben writing shows in the open chat's line and in the list, and goes
    /// by itself; the person's own keys tell Hearth, words the app puts in
    /// the field (a kept draft) do not.
    @Test func typingShowsBothWays() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let app = TalkAppModel(core: core, coreEvents: events.stream) { _ in
            let talk = try CoreTalk(core: core, emojiNames: { _ in "" })
            return (talk, talk.events)
        }
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.session.signIn.login = "demo"
        app.session.signIn.password = "demo"
        await app.session.signIn.submitCredentials()
        let talk = try #require(app.talk, "not signed in: \(app.session.signIn.error ?? "no word why")")
        await app.openTalk()
        talk.start()
        defer { talk.stop() }
        await app.list?.refresh()
        let list = try #require(app.list)
        let row = { (list.pinned + list.rows).first { $0.chat.name == "Ben Okafor" } }
        let ben = try #require(row()?.chat)
        let chat = try #require(app.open(chat: ben.id))
        await chat.opened()
        func post(_ path: String, _ body: String) async throws -> Data {
            var r = URLRequest(url: URL(string: standin! + path)!)
            r.httpMethod = "POST"
            r.setValue("application/json", forHTTPHeaderField: "Content-Type")
            r.httpBody = Data(body.utf8)
            return try await URLSession.shared.data(for: r).0
        }
        func typed() async throws -> Int {
            struct Log: Decodable { struct One: Decodable { let room: Int64 }; let typed: [One] }
            return try JSONDecoder().decode(Log.self, from: await post("/standin/talk/typed", "{}")).typed.filter { $0.room == ben.id }.count
        }
        func until(_ seconds: Double, _ ok: () async throws -> Bool) async throws -> Bool {
            for _ in 0..<Int(seconds * 20) {
                if try await ok() { return true }
                try await Task.sleep(for: .milliseconds(50))
            }
            return false
        }
        // The stream is open once Ben's typing comes by it.
        #expect(try await until(15) {
            _ = try await post("/standin/talk/typing", "{\"room\":\(ben.id)}")
            return chat.status == "typing…"
        })
        #expect(row()?.line == .typing("typing…"))
        #expect(try await until(8) { chat.status != "typing…" })
        #expect(row()?.line != .typing("typing…"))

        let before = try await typed()
        chat.draft = "A draft kept from before"
        try await Task.sleep(for: .milliseconds(300))
        #expect(try await typed() == before, "words the app put there")
        chat.write("A draft kept from before, and more")
        #expect(try await until(2) { try await typed() == before + 1 })
        // Sent, and the next message begun at once.
        chat.send()
        chat.write("And")
        #expect(try await until(2) { try await typed() == before + 2 })
        chat.write("")
    }

    /// The composer's picker over the core: the stand-in's packs (a
    /// Telegram pack and an admin's), a pack's sticker sent and read by
    /// Ben as the web sends it, the recent list, and the search by a
    /// pack's title and by the emoji's name the app gives.
    @Test func pickerSendsAStickerBenReads() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let names: @Sendable (String) -> String = { $0.unicodeScalars.first == "\u{2764}" ? "HEAVY BLACK HEART" : "" }
        let app = TalkAppModel(core: core, coreEvents: events.stream) { _ in
            let talk = try CoreTalk(core: core, emojiNames: names)
            return (talk, talk.events)
        }
        let run = Task { await app.run() }
        defer { run.cancel() }
        app.session.signIn.login = "demo"
        app.session.signIn.password = "demo"
        await app.session.signIn.submitCredentials()
        let talk = try #require(app.talk, "not signed in: \(app.session.signIn.error ?? "no word why")")
        await app.openTalk()
        talk.start()
        defer { talk.stop() }
        await app.list?.refresh()
        let list = try #require(app.list)
        let ben = try #require((list.pinned + list.rows).first { $0.chat.name == "Ben Okafor" }?.chat)
        let chat = try #require(app.open(chat: ben.id))
        await chat.opened()
        let picker = PickerModel(talk: talk, roomId: ben.id, pause: .zero)
        await picker.load()
        #expect(picker.picker?.packs.map(\.title) == ["Stand-in pack", "Admin pack"])
        #expect(picker.tabs == [.stickers, .xkcd], "no GIFs without GIPHY's key")
        picker.query = "heart"
        #expect(picker.found?.map(\.stickerId) == [303])
        picker.query = "admin"
        #expect(picker.found?.map(\.stickerId) == [9])
        picker.query = ""
        let blue = try #require(picker.picker?.packs.first?.stickers.first)
        #expect(await picker.send(blue))
        let read = { chat.items.contains { if case .message(let m) = $0 { m.message.summary == "Got it: sticker 302 of pack 12" } else { false } } }
        for _ in 0..<150 where !read() {
            try await Task.sleep(for: .milliseconds(100))
            chat.reload()
        }
        #expect(read())
        await picker.load()
        #expect(picker.picker?.recent.map(\.stickerId) == [302])
    }
}
