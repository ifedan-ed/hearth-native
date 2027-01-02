// What another app shares to Hearth Talk: the box its extension fills
// (ShareBox), Send to's share (SharesModel), and the share sent to the chat
// chosen (TalkAppModel), over the sample chats.

import Foundation
import HearthCore
import Testing
@testable import HearthKit
@testable import ShareKit
@testable import TalkKit

/// A box in a folder of its own, removed with the test.
final class TestBox {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent("shares-\(UUID().uuidString)")
    var box: ShareBox { ShareBox(root: root) }

    deinit { try? FileManager.default.removeItem(at: root) }

    /// A share left as the extension leaves one.
    @discardableResult
    func share(_ text: String = "", files: [String] = [], at: Date = Date()) throws -> WaitingShare {
        let id = try box.begin()
        let staged = try files.map { name -> StagedShare in
            let folder = box.folder(id).appendingPathComponent(UUID().uuidString)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let file = folder.appendingPathComponent(name)
            try Data(name.utf8).write(to: file)
            return StagedShare(file: file, name: name, kind: .file)
        }
        return try box.keep(id, text: text, files: staged, at: at)
    }

    /// What lies in the box's folder.
    var held: [String] { (try? FileManager.default.contentsOfDirectory(atPath: root.path)) ?? [] }
}

struct ShareBoxTests {
    @Test func theTextsAndLinksOrElseWhatWasTyped() {
        // Safari: the page's title beside its address.
        #expect(ShareBox.words(typed: ["Bread recipe"], shared: ["https://example.com/bread"]) == "https://example.com/bread")
        #expect(ShareBox.words(typed: [" Bread recipe\n"], shared: []) == "Bread recipe")
        #expect(ShareBox.words(typed: ["Two"], shared: ["  "]) == "Two")
        #expect(ShareBox.words(typed: [], shared: ["One", "One", "https://example.com"]) == "One\nhttps://example.com")
        #expect(ShareBox.words(typed: [], shared: []) == "")
    }

    @Test func aShareWaitsWithItsFilesAndGoesWhole() throws {
        let test = TestBox()
        #expect(test.box.waiting().isEmpty)
        let kept = try test.share("For Saturday", files: ["hills.png", "Plan.txt"])
        let found = try #require(test.box.waiting().first)
        #expect(found.text == "For Saturday" && found.files.map(\.name) == ["hills.png", "Plan.txt"])
        #expect(found.id == kept.id && kept.files.map(\.name) == found.files.map(\.name))
        #expect(try Data(contentsOf: found.files[1].url) == Data("Plan.txt".utf8))
        // One sent: the others wait still.
        test.box.remove(found.files[0])
        #expect(test.box.waiting().first?.files.map(\.name) == ["Plan.txt"])
        test.box.remove(found.id)
        #expect(test.box.waiting().isEmpty && test.held.isEmpty)
    }

    @Test func theOldestWaitsFirst() throws {
        let test = TestBox()
        let now = Date()
        try test.share("second", at: now)
        try test.share("first", at: now.addingTimeInterval(-60))
        #expect(test.box.waiting().map(\.text) == ["first", "second"])
    }

    @Test func aShareNeverFinishedIsLeftAloneThenRemoved() throws {
        let test = TestBox()
        _ = try test.box.begin()
        #expect(test.box.waiting().isEmpty && test.held.count == 1, "it may be being read now")
        #expect(test.box.waiting(now: Date().addingTimeInterval(2 * ShareBox.abandonedAfter)).isEmpty && test.held.isEmpty)
    }

    @Test func aShareWithNothingLeftIsRemoved() throws {
        let test = TestBox()
        let kept = try test.share(files: ["hills.png"])
        test.box.remove(kept.files[0])
        #expect(test.box.waiting().isEmpty && test.held.isEmpty)
    }

    @Test func theQuestionAndTheNotificationsWords() throws {
        let test = TestBox()
        let one = try test.share(files: ["a.png"]), two = try test.share("Look", files: ["a.png", "b.png"])
        #expect(one.question("Ada Okafor") == "Send to Ada Okafor?")
        #expect(two.question("Ada Okafor") == "Send 2 files to Ada Okafor?")
        #expect(one.summary == "1 file" && two.summary == "2 files")
        #expect(try test.share("https://example.com/bread").summary == "Link")
        #expect(try test.share("Bring the cool box").summary == "Text")
    }
}

@MainActor
struct SharesTests {
    let test = TestBox()
    let talk = samples()

    /// Talk over the box and the sample chats; signed out without `account`.
    func app(signedIn: Bool = true) -> (model: TalkAppModel, core: FakeCore) {
        let core = FakeCore()
        if signedIn {
            core.kept = account()
            core.restored = Restored(account: account(), offline: false)
        }
        let shares = SharesModel(box: test.box) { $0.pathExtension == "png" ? .init(mime: "image/png", width: 40, height: 30) : .init(mime: "text/plain") }
        return (TalkAppModel(core: core, coreEvents: CoreEvents().stream, shares: shares) { [talk] _ in (talk, talk.events) }, core)
    }

    /// The files sent to a chat, by name, the oldest first.
    func sent(_ room: Int64) throws -> [String] {
        try talk.messages(roomId: room, beforeSeq: nil, limit: 100).filter { $0.key.hasPrefix("local-") }.compactMap {
            switch $0.body {
            case .photo(let m, _), .video(let m, _), .file(let m, _): m.name
            default: nil
            }
        }
    }

    @Test func wordsWaitInTheFieldOfTheChatChosen() async throws {
        try test.share("https://example.com/bread")
        let (model, _) = app()
        model.shares.look()
        #expect(model.shares.waiting?.text == "https://example.com/bread")
        await model.sendShared(to: 5)
        #expect(model.askedChat == 5 && model.shares.waiting == nil && test.held.isEmpty)
        #expect(try sent(5).isEmpty)
        let chat = try #require(model.open(chat: 5))
        #expect(chat.draft == "https://example.com/bread")
        // Once: the chat opened again has them as its draft, not twice.
        model.closed(chat: chat)
        #expect(model.open(chat: 5, resuming: chat)?.draft == "https://example.com/bread")
    }

    @Test func wordsComeAfterThoseWrittenThere() async throws {
        try test.share("https://example.com/bread")
        let (model, _) = app()
        let hidden = try #require(model.open(chat: 5))
        hidden.draft = "Look: "
        model.closed(chat: hidden)
        model.shares.look()
        await model.sendShared(to: 5)
        #expect(model.open(chat: 5, resuming: hidden)?.draft == "Look:\nhttps://example.com/bread")
    }

    @Test func filesGoInOrderAndTheirCopiesAreRemoved() async throws {
        try test.share("For Saturday", files: ["hills.png", "Plan.txt"])
        let (model, _) = app()
        let chat = try #require(model.open(chat: 5))
        model.shares.look()
        await model.sendShared(to: 5)
        #expect(try sent(5) == ["hills.png", "Plan.txt"])
        #expect(chat.draft == "For Saturday" && test.held.isEmpty && model.notice == nil)
        let photo = try #require(chat.items.compactMap { item -> Media? in
            if case .message(let m) = item, case .photo(let media, _) = m.message.body, media.name == "hills.png" { media } else { nil }
        }.first)
        #expect(photo.mime == "image/png" && photo.width == 40 && photo.height == 30)
    }

    @Test func aFileNotSentIsSaidAndTheOthersGo() async throws {
        try test.share(files: ["film.mov", "Plan.txt"])
        talk.refuse(file: "film.mov")
        let (model, _) = app()
        await model.cameToFront()
        await model.sendShared(to: 5)
        #expect(try sent(5) == ["Plan.txt"])
        #expect(model.notice != nil && test.held.isEmpty)
    }

    /// Talk behind when a file is refused (a locked device lets nobody
    /// read it): it waits again, and nothing sent goes twice.
    @Test func whatIsRefusedBehindWaitsAgain() async throws {
        try test.share(files: ["Plan.txt", "film.mov"])
        talk.refuse(file: "film.mov")
        let (model, _) = app()
        model.shares.look()
        await model.sendShared(to: 5)
        #expect(try sent(5) == ["Plan.txt"] && model.notice == nil)
        model.shares.look()
        #expect(model.shares.waiting?.files.map(\.name) == ["film.mov"])
    }

    @Test func cancelDropsTheShareAndTheNextIsAskedAbout() throws {
        let now = Date()
        try test.share(files: ["hills.png"], at: now.addingTimeInterval(-60))
        try test.share("Bread recipe", at: now)
        let (model, _) = app()
        model.shares.look()
        #expect(model.shares.waiting?.files.count == 1)
        model.shares.look()
        #expect(model.shares.waiting?.files.count == 1, "the one asked about stays")
        model.shares.cancel()
        #expect(model.shares.waiting?.text == "Bread recipe" && test.held.count == 1)
        model.shares.cancel()
        #expect(model.shares.waiting == nil && test.held.isEmpty)
    }

    @Test func aShareWaitsThroughTheSignIn() async throws {
        try test.share("Bread recipe")
        let (out, _) = app(signedIn: false)
        await out.cameToFront()
        #expect(out.talk == nil && out.shares.waiting?.text == "Bread recipe")
        await out.sendShared(to: 5)
        #expect(out.shares.waiting != nil && test.held.count == 1, "nobody to send it as")
    }

    @Test(.timeLimit(.minutes(1))) func aWipedDeviceKeepsNoneASignedOutOneDoes() async throws {
        try test.share("Bread recipe")
        let (model, _) = app()
        model.shares.look()
        model.session.handle(.signedOut)
        #expect(model.talk == nil && model.shares.waiting != nil && test.held.count == 1)
        let (wiped, _) = app()
        wiped.shares.look()
        wiped.session.handle(.wiped)
        #expect(wiped.shares.waiting == nil && test.held.isEmpty)
    }

    /// Words shared from another app go into the field after what was
    /// written there, and nothing is sent; what was open over the chat
    /// closes, and the words of an edit under way are not mixed in.
    @Test func sharedWordsLeaveAnEditAndCloseWhatIsOpen() throws {
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        let own = try #require(chat.items.compactMap { item -> ChatMessage? in
            if case .message(let m) = item, m.message.own, case .text = m.message.body { m.message } else { nil }
        }.first)
        chat.thread = own
        chat.finding = "a"
        chat.startSelecting(own)
        chat.shared("")
        #expect(chat.thread == nil && chat.finding == nil && chat.selected == nil && chat.draft.isEmpty)
        chat.edit(own)
        chat.shared("Bread recipe")
        #expect(chat.editing == nil && chat.draft == "Bread recipe")
    }
}
