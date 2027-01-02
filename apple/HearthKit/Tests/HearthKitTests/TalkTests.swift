// Hearth Talk's models over the sample chats (FakeTalk): the list, a
// chat's grouping and actions, calls, the attach sheet, the shared
// session, and the budgets (plan section 1: the list from the store 100
// ms, a chat's last 50 messages 100 ms, a send shown 16 ms).

import Foundation
import HearthCore
import Testing
@testable import HearthKit
@testable import TalkKit

/// A fixed day for the samples: Thursday 3 December 2026, 10:00, in UTC.
let talkCalendar: Calendar = {
    var c = Calendar(identifier: .gregorian)
    c.timeZone = TimeZone(identifier: "UTC")!
    return c
}()
let talkNow = talkCalendar.date(from: DateComponents(year: 2026, month: 12, day: 3, hour: 10))!
let talkTime = ChatTime(calendar: talkCalendar, locale: Locale(identifier: "en_GB"))

@MainActor
func samples(settle: Duration? = nil) -> FakeTalk {
    FakeTalk(now: talkNow, calendar: talkCalendar, settleAfter: settle)
}

@MainActor
struct ChatListModelTests {
    @Test func pinnedChatsLeadAndTheRestFollowNewestFirst() {
        let list = ChatListModel(talk: samples(), time: talkTime, now: { talkNow })
        #expect(list.pinned.map(\.shortName) == ["Family", "Ada", "Design"])
        #expect(list.rows.map(\.chat.name) == ["Grace Bello", "Sam Adeyemi", "Ngozi Eze", "Five-a-side", "Weekend trip",
                                               "Chidi Obi", "Bisi Lawal", "Tunde Bakare"])
        #expect(list.rows.map(\.time) == ["08:55", "08:31", "Yesterday", "Yesterday", "Tuesday", "Monday", "Sunday", "25/11"])
    }

    @Test func rowsSayWhatTheLastMessageIs() {
        let list = ChatListModel(talk: samples(), time: talkTime, now: { talkNow })
        let byName = Dictionary(uniqueKeysWithValues: (list.pinned + list.rows).map { ($0.chat.name, $0.line) })
        #expect(byName["Sam Adeyemi"] == .typing("typing…"))
        #expect(byName["Grace Bello"] == .message(sender: nil, kind: .voice, text: "0:42", ownStatus: nil))
        #expect(byName["Ngozi Eze"] == .message(sender: nil, kind: .text, text: "Thanks, I'll bring the speaker", ownStatus: .read))
        #expect(byName["Five-a-side"] == .message(sender: "Sam", kind: .text, text: "Pitch booked for Thursday 7pm", ownStatus: nil))
    }

    @Test func searchFindsByNameAndMessageAndDropsThePinnedRow() {
        let list = ChatListModel(talk: samples(), time: talkTime, now: { talkNow })
        list.query = "pitch"
        #expect(list.pinned.isEmpty && list.rows.map(\.chat.name) == ["Five-a-side"])
        list.query = "ada"
        #expect(list.rows.map(\.chat.name) == ["Ada Okafor"])
        list.query = ""
        #expect(list.pinned.count == 3)
    }

    @Test func swipesPinMuteAndRead() async {
        let talk = samples()
        let list = ChatListModel(talk: talk, time: talkTime, now: { talkNow })
        let grace = list.rows[0].chat
        await list.togglePinned(grace)
        #expect(list.pinned.map(\.shortName).contains("Grace"))
        await list.toggleMuted(grace)
        #expect(try! talk.room(id: grace.id)!.muted)
        #expect(talk.unreadTotal() == 3 + 0)  // Design is muted; Grace now too
        await list.markRead(list.pinned[0].chat)
        #expect(list.pinned[0].chat.unread == 0)
    }
}

@MainActor
struct ChatModelTests {
    @Test func messagesAreGroupedByDayAndRun() {
        let chat = ChatModel(talk: samples(), roomId: 5, time: talkTime, now: { talkNow })
        let shape = chat.items.map { item -> String in
            switch item {
            case .day(let label, _): return "[\(label)]"
            case .message(let m): return "\(m.message.key)\(m.startsRun ? "<" : "")\(m.endsRun ? ">" : "")"
            }
        }
        // Yesterday 21:14 Ada; 21:15 me; 21:20 Ada (a new run: me between).
        // Today 09:05 me; 09:07 Ada voice and sticker (one run); 09:36 and
        // 09:38 me (one run); between them 09:20 to 09:22 Ada's GIF, a
        // forwarded message and a link with its preview (one run).
        #expect(shape == ["[Yesterday]", "a1<>", "a2<>", "a3<>", "[Today]", "a4<>", "a5<", "a6>", "a9<", "a10", "a11>", "a7<", "a8>"])
        #expect(chat.status == "online")
        #expect(chat.chat?.name == "Ada Okafor")
    }

    @Test func aSendShowsAtOnceThenSettles() async throws {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        chat.draft = "On my way"
        #expect(chat.canSend)
        chat.send()
        guard case .message(let last) = chat.items.last else { Issue.record("no message"); return }
        #expect(last.message.summary == "On my way" && last.message.status == .sending && chat.draft.isEmpty)
        talk.settle(roomId: 5)
        chat.reload()
        guard case .message(let settled) = chat.items.last else { return }
        #expect(settled.message.status == .sent && settled.message.seq == 12)
    }

    @Test func aReplyQuotesTheMessage() {
        let chat = ChatModel(talk: samples(), roomId: 5, time: talkTime, now: { talkNow })
        guard case .message(let photo) = chat.items[3] else { Issue.record("no photo"); return }
        chat.reply(to: photo.message)
        chat.draft = "Gorgeous"
        chat.send()
        guard case .message(let last) = chat.items.last else { return }
        #expect(last.message.replyTo == Quote(seq: 3, senderName: "Ada Okafor", text: "Lekki at sunset"))
        #expect(chat.replyingTo == nil)
    }

    @Test func reactingTogglesAndDeletingLeavesNoMark() {
        let chat = ChatModel(talk: samples(), roomId: 5, time: talkTime, now: { talkNow })
        let message = { (key: String) -> ChatMessage in
            chat.items.compactMap { if case .message(let m) = $0, m.message.key == key { m.message } else { nil } }[0]
        }
        chat.react(message("a4"), "❤️")
        #expect(message("a4").reactions == [Reaction(emoji: "❤️", count: 2, mine: true)])
        chat.react(message("a4"), "❤️")
        #expect(message("a4").reactions == [Reaction(emoji: "❤️", count: 1, mine: false)])
        chat.delete(message("a8"), forEveryone: true)
        #expect(!chat.items.contains { $0.id == "a8" })
        chat.delete(message("a7"), forEveryone: false)
        #expect(!chat.items.contains { $0.id == "a7" })
    }

    @Test func aDeletedChatLeavesTheListAndADirectOneIsNotDeletedForEveryone() async throws {
        let list = ChatListModel(talk: samples(), time: talkTime, now: { talkNow })
        let chat = try #require((list.pinned + list.rows).first { $0.chat.kind == .direct }?.chat)
        await list.delete(chat, forEveryone: true)
        #expect(list.notDeleted != nil && (list.pinned + list.rows).contains { $0.id == chat.id })
        list.notDeleted = nil
        await list.delete(chat, forEveryone: false)
        #expect(list.notDeleted == nil && !(list.pinned + list.rows).contains { $0.id == chat.id })
    }

    @Test func aThreadEndsWithItsMessage() throws {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        guard case .message(let root) = chat.items.last else { Issue.record("no message"); return }
        let thread = ThreadModel(talk: talk, roomId: 5, rootKey: root.message.key, time: talkTime, now: { talkNow })
        #expect(!thread.gone)
        try talk.delete(roomId: 5, key: root.message.key, forEveryone: true)
        thread.reload()
        #expect(thread.gone)
    }

    /// Touch and hold's actions beyond the old menu (Maintainer, 2026-12-08):
    /// Edit puts one's own words in the field and sends them as the
    /// message's new words; someone else's never.
    @Test func editingChangesOnesOwnWordsOnly() {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        chat.draft = "Running late"
        chat.send()
        talk.settle(roomId: 5)
        chat.reload()
        guard case .message(let mine) = chat.items.last else { Issue.record("no message"); return }
        chat.edit(mine.message)
        #expect(chat.editing?.key == mine.message.key && chat.draft == "Running late")
        chat.draft = "Running ten minutes late"
        chat.send()
        guard case .message(let after) = chat.items.last else { return }
        #expect(after.message.body == .text("Running ten minutes late") && after.message.edited && chat.editing == nil)
        guard case .message(let theirs) = chat.items.first(where: { if case .message(let m) = $0 { !m.message.own } else { false } }) else { return }
        chat.edit(theirs.message)
        #expect(chat.editing == nil)
    }

    @Test func pinsShowInTheBarAndTurnRound() async {
        let chat = ChatModel(talk: samples(), roomId: 5, time: talkTime, now: { talkNow })
        let messages = chat.items.compactMap { if case .message(let m) = $0 { m.message } else { nil } }
        await chat.pin(messages[0], true)
        await chat.pin(messages[1], true)
        #expect(chat.pins.map(\.message.key) == [messages[1].key, messages[0].key])
        #expect(chat.items.contains { if case .message(let m) = $0 { m.message.key == messages[0].key && m.message.pinned } else { false } })
        chat.nextPin()
        #expect(chat.pinShown == 1)
        chat.nextPin()
        #expect(chat.pinShown == 0)
        await chat.pin(messages[1], false)
        #expect(chat.pins.map(\.message.key) == [messages[0].key])
    }

    @Test func selectingCopiesAndDeletesTheChosen() {
        let chat = ChatModel(talk: samples(), roomId: 5, time: talkTime, now: { talkNow })
        let texts = chat.items.compactMap { if case .message(let m) = $0, case .text = m.message.body { m.message } else { nil } }
        chat.startSelecting(texts[0])
        chat.toggleSelected(texts[1])
        #expect(chat.selected == [texts[0].key, texts[1].key])
        #expect(chat.selectedText.split(separator: "\n").count == 2)
        chat.toggleSelected(texts[0])
        chat.toggleSelected(texts[1])
        #expect(chat.selected == nil)
        chat.startSelecting(texts[0])
        chat.deleteSelected(forEveryone: false)
        #expect(chat.selected == nil && !chat.items.contains { $0.id == texts[0].key })
    }

    @Test func aThreadsRepliesStayInTheThreadAndCount() {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        guard case .message(let root) = chat.items.first(where: { if case .message = $0 { true } else { false } }) else { return }
        let thread = ThreadModel(talk: talk, roomId: 5, rootKey: root.message.key, time: talkTime, now: { talkNow })
        thread.draft = "About that"
        thread.send()
        let inThread = thread.items.compactMap { if case .message(let m) = $0 { m.message } else { nil } }
        #expect(inThread.map(\.summary) == [root.message.summary, "About that"])
        chat.reload()
        #expect(chat.items.contains { if case .message(let m) = $0 { m.message.key == root.message.key && m.message.replies == 1 } else { false } })
        #expect(!chat.items.contains { if case .message(let m) = $0 { m.message.summary == "About that" } else { false } })
    }

    @Test func forwardingCopiesToTheChatsChosen() async throws {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        guard case .message(let photo) = chat.items[3] else { return }
        await chat.forward(photo.message, to: [9, 4])
        #expect(try talk.messages(roomId: 9, beforeSeq: nil, limit: 50).last?.body == photo.message.body)
        #expect(try talk.messages(roomId: 4, beforeSeq: nil, limit: 50).last?.summary == "Lekki at sunset")
    }

    /// The server writes as one sender (0) under many names: a bot's run
    /// ends where another bot's begins, so each gets its own name line.
    @Test func eachBotStartsItsOwnRun() {
        let at = ChatTime.ms(talkNow)
        let bot = { (key: String, name: String, ms: Int64) in
            ChatMessage(key: key, seq: 1, roomId: 1, senderId: 0, senderName: name, own: false, bot: true, sentAtMs: at + ms,
                        body: .text("x"))
        }
        let items = ChatModel.items([bot("b1", "CI", 0), bot("b2", "CI", 1000), bot("b3", "Copilot", 2000)], time: talkTime,
                                    now: talkNow, group: true)
        let runs = items.compactMap { item -> String? in
            guard case .message(let m) = item else { return nil }
            return "\(m.message.key)\(m.startsRun ? "<" : "")\(m.endsRun ? ">" : "")"
        }
        #expect(runs == ["b1<", "b2>", "b3<>"])
    }

    /// A group made as Standard is marked so in the list; one made as
    /// Encrypted is not.
    @Test func aNewGroupKeepsItsKind() async throws {
        let talk = samples()
        let team = try await talk.createGroup(name: "Team", userIds: [12, 13], standard: true)
        let quiet = try await talk.createGroup(name: "Quiet", userIds: [12], standard: false)
        #expect(try talk.room(id: team)?.standard == true)
        #expect(try talk.room(id: quiet)?.standard == false)
        #expect(try talk.room(id: team)?.members == 3)
    }

    /// The chat with the sample links: each message's words are runs of
    /// plain text and links by the core's rules; a tracking link is drawn
    /// shortened and opens whole; names with underscores stay words, and
    /// what is typed between two pairs of underscores is bold.
    @Test func aMessagesLinksAreFoundAndLongOnesShortened() {
        let chat = ChatModel(talk: samples(), roomId: Samples.linksRoom, time: talkTime, now: { talkNow })
        let items = chat.items.compactMap { if case .message(let m) = $0 { m } else { nil } }
        func item(_ key: String) -> MessageItem { items.first { $0.message.key == key }! }
        func words(_ key: String) -> [String] { item(key).blocks.flatMap(\.spans).map(\.text) }
        #expect(item("l1").blocks == [MessageBlock(spans: [MessageSpan(text: "https://example.com/guide",
                                                             link: MessageLink(address: "https://example.com/guide", copy: "https://example.com/guide",
                                                                               shown: "https://example.com/guide"))])])
        #expect(Samples.longLink.count > 300)
        #expect(item("l2").links.map(\.address) == [Samples.longLink])
        #expect(words("l2") == ["shop.example.com/track/click…9f8e7d6c5b4a"])
        #expect(words("l3") == ["The notes are at ", "https://example.com/wiki/Trip_(2026)?tab=plan&day=2", ", have a look."])
        #expect(item("l4").links.map(\.address) == ["mailto:ada@example.com", "https://www.example.org/contact"])
        #expect(item("l4").links.map(\.copy) == ["ada@example.com", "https://www.example.org/contact"])
        #expect(item("l5").links.isEmpty && words("l5") == ["Rename trip_plan_final_v2.txt to trip_plan.txt, not ", "draft"])
        #expect(item("l5").blocks[0].spans.map(\.bold) == [false, true])
        #expect(item("l7").links.map(\.copy) == ["+234-800-555-0100"])
        // A photo with no caption has no words of its own.
        #expect(items.last?.blocks.isEmpty == true)
    }

    /// The rules of a run (docs/design.md, Hearth Talk, "Bubbles"), in
    /// the samples' group that holds one of everything: a member's name
    /// once at the head of their run, their picture and the tail once at
    /// its foot; one's own bubbles have the tail alone; a direct chat has
    /// neither names nor pictures; a pill for each day.
    @Test func aRunHasOneNameOnePictureAndOneTail() {
        let chat = ChatModel(talk: samples(), roomId: Samples.tripRoom, time: talkTime, now: { talkNow })
        let items = chat.items.compactMap { if case .message(let m) = $0 { m } else { nil } }
        func marks(_ key: String) -> String {
            let m = items.first { $0.message.key == key }!
            return (m.showsName ? "name " : "") + (m.showsAvatar ? "picture " : "") + (m.hasTail ? "tail" : "")
        }
        // Grace's two (one run), Sam's reply, one's own card and words
        // (one run), Tunde's call.
        #expect(["w1", "w2", "w3", "w4", "w5", "w6"].map(marks) == ["name ", "picture tail", "name picture tail", "", "tail", "name picture tail"])
        let days = chat.items.compactMap { if case .day(let label, _) = $0 { label } else { nil } }
        #expect(days == ["Monday", "Tuesday"])
        // The day's first message starts a run whoever wrote the last one.
        #expect(marks("w7") == "name picture tail")

        let direct = ChatModel(talk: samples(), roomId: 5, time: talkTime, now: { talkNow })
        let theirs = direct.items.compactMap { if case .message(let m) = $0 { m } else { nil } }
        #expect(theirs.allSatisfy { !$0.showsName && !$0.showsAvatar })
        #expect(theirs.map(\.hasTail) == [true, true, true, true, false, true, false, false, true, false, true])
    }

    /// Messages further apart than five minutes are two runs, each with
    /// its own tail, though one person wrote both.
    @Test func aPauseEndsARun() {
        let at = ChatTime.ms(talkNow)
        let said = { (key: String, ms: Int64) in
            ChatMessage(key: key, seq: 1, roomId: 1, senderId: 12, senderName: "Grace Bello", own: false, sentAtMs: at + ms, body: .text("x"))
        }
        let items = ChatModel.items([said("p1", 0), said("p2", 4 * 60_000), said("p3", 10 * 60_000)], time: talkTime, now: talkNow, group: true)
        let tails = items.compactMap { item -> String? in
            guard case .message(let m) = item else { return nil }
            return "\(m.message.key)\(m.showsName ? " name" : "")\(m.hasTail ? " tail" : "")"
        }
        #expect(tails == ["p1 name", "p2 tail", "p3 name tail"])
    }

    /// A call's line stands alone: never in a run with the bubbles or the
    /// calls around it, so it has the gap between runs above it and the
    /// next line has it too (Tunde's sample: a call, three voice notes, a
    /// day, two calls).
    @Test func aCallLineStandsAlone() {
        let chat = ChatModel(talk: samples(), roomId: 25, time: talkTime, now: { talkNow })
        let lines = chat.items.map { item -> String in
            switch item {
            case .day: "day"
            case .message(let m): "\(m.message.key)\(m.startsRun ? " starts" : "")\(m.hasTail ? " tail" : "")"
            }
        }
        #expect(lines == ["day", "t1 starts tail", "t2 starts", "t3", "t4 tail", "day", "t5 starts tail", "t6 starts tail", "c25 starts tail"])
    }

    /// A message's Markdown is the core's blocks (one reader for both
    /// apps), and where a message shows as one line it has no marks: the
    /// pinned bar, a preview.
    @Test func aMessagesMarkdownIsItsBlocksAndItsOneLineHasNoMarks() {
        let chat = ChatModel(talk: samples(), roomId: Samples.tripRoom, time: talkTime, now: { talkNow })
        let items = chat.items.compactMap { if case .message(let m) = $0 { m } else { nil } }
        func kinds(_ key: String) -> [MessageBlockKind] { items.first { $0.message.key == key }!.blocks.map(\.kind) }
        #expect(kinds("w7") == [.heading(2), .item(number: 1, checked: nil), .item(number: 2, checked: nil), .item(number: 3, checked: nil),
                                .item(number: nil, checked: true), .item(number: nil, checked: false)])
        #expect(kinds("w9") == [.table])
        #expect(kinds("w10") == [.paragraph, .code, .paragraph])
        let code = items.first { $0.message.key == "w10" }!.blocks[1]
        #expect(code.text == "=SUM(B2:B8) / COUNT(B2:B8)")
        let quote = items.first { $0.message.key == "w8" }!
        #expect(quote.blocks.map(\.quote) == [1, 0])
        #expect(quote.links.map(\.address) == ["https://example.org/roads/a1_(north)"])
        let table = items.first { $0.message.key == "w9" }!.blocks[0]
        #expect(table.rows.count == 3 && table.aligns == [.left, .left, .right])
        #expect(chat.pins.map(\.message.key) == ["w7"])
        #expect(chat.pins.first?.message.summary == "Plan Leave at 7:30 Breakfast in Ibadan Abeokuta There by noon Fuel Snacks")
        #expect(MessageText.plain("**bold** and `code` in [a link](https://example.org)") == "bold and code in a link")
    }

    @Test func aGroupOfOneHasOneMember() {
        #expect(MessageText.members(1) == "1 member")
        #expect(MessageText.members(0) == "0 members")
        #expect(MessageText.members(2) == "2 members")
    }

    /// The person's own changes to the field tell the others, a correction
    /// too; an emptied field, a kept draft and a message put there to be
    /// changed do not. A thread's field as the chat's.
    @Test func onlyThePersonsOwnKeysAreTyping() throws {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 17, time: talkTime, now: { talkNow })
        chat.draft = "Kept from before"
        #expect(talk.typed.isEmpty)
        chat.write("Kept from before!")
        chat.write("Kept from before")
        chat.write("Kept from before")
        #expect(talk.typed == [17, 17])
        chat.write("")
        chat.cancelEdit()
        #expect(talk.typed == [17, 17])
        let thread = ThreadModel(talk: talk, roomId: 17, rootKey: "none", time: talkTime, now: { talkNow })
        thread.write("Yes")
        #expect(talk.typed == [17, 17, 17])
        #expect(thread.draft == "Yes")
    }

    @Test func aGroupsStatusIsItsSizeAndTyping() {
        let chat = ChatModel(talk: samples(), roomId: 17, time: talkTime, now: { talkNow })
        #expect(chat.status == "10 members")
        chat.typing(["Sam"])
        #expect(chat.status == "Sam is typing…")
    }
}

@MainActor
final class FakeMedia: CallMedia {
    var changed: (@MainActor (CallMediaChange) -> Void)?
    var log: [String] = []
    /// What happens while LiveKit is still opening the room.
    var connecting: (@MainActor () async throws -> Void)?
    func connect(_ join: CallTicket, microphone: Bool, camera: Bool) async throws {
        log.append("connect \(join.callId) mic=\(microphone) cam=\(camera) key=\(join.key.count)")
        try await connecting?()
    }
    /// LiveKit's own report as the room is left (its delegate hears the
    /// disconnect): on for the tests of the order of a hang-up.
    var reportsLeaving = false
    private(set) var stopping = false
    func stopConnecting() { stopping = true }
    func leave() async {
        log.append("leave")
        if reportsLeaving { changed?(.disconnected) }
    }
    func setMicrophone(_ on: Bool) async {
        log.append("mic \(on)")
        if !on && !turnsOff { changed?(.muteFailed) }
        if on && microphone != .allowed { changed?(.notAllowed(.microphone)) }
    }
    func setCamera(_ on: Bool) async {
        log.append("cam \(on)")
        if !on && !turnsOff { changed?(.cameraOffFailed) }
        if on && cameraAccess != .allowed { changed?(.notAllowed(.camera)) }
    }
    /// False: the microphone and the camera stay on whatever they are asked.
    var turnsOff = true
    var microphone = CallAccess.allowed
    var cameraAccess = CallAccess.allowed
    func access(_ device: CallDevice) -> CallAccess { device == .microphone ? microphone : cameraAccess }
    func setSpeaker(_ on: Bool) { log.append("speaker \(on)") }
    func switchCamera() async { log.append("switch") }
    /// The screen: what the person answers on the system's sheet, and
    /// whether it is shared.
    var agrees = true
    private(set) var shares = false
    func shareScreen() {
        log.append("share")
        if agrees { shared(true) }
    }
    func stopSharing() {
        guard shares else { return }
        log.append("stop sharing")
        shared(false)
    }
    /// The system's own word, as its control gives it.
    func shared(_ on: Bool) {
        shares = on
        changed?(.sharing(on))
    }
    func setKey(_ key: [UInt8], index: UInt32) { log.append("key \(index)") }
    /// What the next sample of received bytes says.
    var bytes: UInt64? = 0
    func receivedBytes() async -> UInt64? { bytes }
    var received: (@MainActor (String, [UInt8], String?) -> Void)?
    func move(url: String, token: String) async throws { log.append("move \(url)") }
    func send(_ data: [UInt8], topic: String, to: String?) async {
        log.append("send \(topic) \(String(decoding: data, as: UTF8.self))" + (to.map { " to \($0)" } ?? ""))
    }
    var isFirst = true
    func isFirst(besides asker: String) -> Bool { isFirst }
}

@MainActor
struct CallModelTests {
    /// Shared on the system's yes alone; stopped here or on the system's
    /// own control, and the call goes on.
    @Test func aScreenIsSharedAndStopped() async {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 5, title: "Ada", video: false)
        call.toggleSharing()
        #expect(!call.mayShare && media.log.isEmpty)
        await call.start()
        #expect(call.mayShare)
        media.agrees = false
        call.toggleSharing()
        #expect(!call.sharing && call.trouble == nil && media.log.last == "share")
        media.agrees = true
        call.toggleSharing()
        #expect(call.sharing && !call.muted)
        call.toggleSharing()
        #expect(!call.sharing && media.log.last == "stop sharing")
        call.toggleSharing()
        media.shared(false)
        #expect(!call.sharing && call.phase == .calling && call.trouble == nil)
        media.changed?(.sharingFailed)
        #expect(!call.sharing && call.trouble == .screenNotShared)
        call.toggleSharing()
        #expect(call.sharing && call.trouble == nil)
        await call.hangUp()
    }

    /// However the call ends, and on hold, the screen is shared no more.
    @Test func aSharedScreenEndsWithTheCallAndOnHold() async {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 5, title: "Ada", video: false)
        await call.start()
        call.toggleSharing()
        await call.hold(true)
        #expect(!call.sharing && !media.shares && !call.mayShare)
        call.toggleSharing()
        #expect(!call.sharing)
        await call.hold(false)
        #expect(!call.sharing)
        call.toggleSharing()
        #expect(call.sharing)
        await call.hangUp()
        #expect(!call.sharing && media.log.suffix(2) == ["stop sharing", "leave"])
        call.toggleSharing()
        #expect(!media.shares)

        let lost = FakeMedia()
        let other = CallModel(talk: samples(), media: lost, roomId: 5, title: "Ada", video: false)
        await other.start()
        other.toggleSharing()
        lost.changed?(.disconnected)
        #expect(other.phase == .ended && !other.sharing && !lost.shares)
    }

    /// The call ticket can arrive after Hang up, for the caller or for
    /// the person answering. No microphone, camera, clock or second leave.
    @Test func aLateTicketCannotReopenAnEndedCall() async {
        for outgoing in [true, false] {
            let media = FakeMedia()
            let talk = samples()
            let call = CallModel(talk: talk, media: media, roomId: 5, title: "Ada", video: true)
            talk.beforeTicket = { [weak call] in await call?.hangUp() }
            if outgoing { await call.start() } else { await call.answer(callId: 77) }
            await call.hangUp()
            await call.start()
            #expect(call.phase == .ended && call.endedHere)
            #expect(talk.hungUp == [outgoing ? 905 : 77] && talk.left.isEmpty)
            #expect(media.log == ["leave"])
        }
    }

    @Test func aRemoteEndWhileAnsweringOnlyForgetsTheLateTicket() async {
        let media = FakeMedia()
        let talk = samples()
        let call = CallModel(talk: talk, media: media, roomId: 5, title: "Ada", video: false)
        talk.beforeTicket = { [weak call] in
            await call?.callChanged(callId: 78, active: false)
            #expect(call?.phase == .connecting)
            await call?.callChanged(callId: 77, active: false)
        }
        await call.answer(callId: 77)
        #expect(call.phase == .ended && !call.endedHere)
        #expect(talk.hungUp.isEmpty && talk.left == [77])
        #expect(media.log == ["leave"])
    }

    @Test func controlsUsedBeforeTheTicketChooseWhatToPublish() async {
        let media = FakeMedia()
        let talk = samples()
        let call = CallModel(talk: talk, media: media, roomId: 5, title: "Ada", video: true)
        talk.beforeTicket = { [weak call] in
            await call?.toggleMuted()
            await call?.toggleCamera()
            call?.toggleSpeaker()
        }
        await call.start()
        #expect(media.log.prefix(2) == ["connect 905 mic=false cam=false key=32", "speaker false"])
        await call.hangUp()
    }

    /// Neither a late successful connect nor a late error replaces the
    /// end or restarts the ring. Even a queued callback is harmless.
    @Test func aLateMediaConnectionCannotRestartAnEndedCall() async {
        for fails in [false, true] {
            let media = FakeMedia()
            let talk = samples()
            let call = CallModel(talk: talk, media: media, roomId: 5, title: "Ada", video: false)
            let queued = media.changed
            media.connecting = { [weak call] in
                await call?.hangUp()
                if fails { throw URLError(.notConnectedToInternet) }
            }
            await call.start()
            queued?(.remote(present: true, video: true))
            queued?(.reconnecting(true))
            await call.toggleMuted()
            await call.toggleCamera()
            #expect(call.phase == .ended && call.error == nil && !call.ringing)
            #expect(media.stopping)
            #expect(!call.reconnecting && !call.remoteVideo)
            #expect(talk.hungUp == [905] && talk.left.isEmpty)
            #expect(media.log == ["connect 905 mic=true cam=false key=32", "leave"])
        }
    }

    @Test func aFailedMediaConnectionReleasesTheRoomAndForgetsTheTicket() async {
        let media = FakeMedia()
        let talk = samples()
        let call = CallModel(talk: talk, media: media, roomId: 5, title: "Ada", video: false)
        media.connecting = { throw URLError(.cannotConnectToHost) }
        await call.answer(callId: 77)
        #expect(call.phase == .ended && call.failed && !call.endedHere)
        // Plain words, never the error's own ("Error Domain=...").
        #expect(call.error == "The call could not connect")
        #expect(talk.left == [77] && talk.hungUp.isEmpty)
        #expect(media.log == ["connect 77 mic=true cam=false key=32", "leave"])
    }

    /// Breakout rooms: Hearth's word moves the call into the room the plan
    /// gives, a new board asked of it; the room's board packets draw; a
    /// broadcast counts only from a hidden relay; the plan closed brings
    /// the call back to the main room.
    @Test func aCallFollowsItsBreakoutRoomAndShowsTheBoard() async throws {
        let media = FakeMedia()
        let talk = samples()
        let call = CallModel(talk: talk, media: media, roomId: 17, title: "Workshop", video: false)
        await call.start()
        #expect(call.breakoutRoom == 0 && !media.log.contains { $0.hasPrefix("move") })
        talk.breakoutRoom = 2
        await call.followBreakouts()
        #expect(call.breakoutRoom == 2 && call.breakoutEnds != nil)
        #expect(media.log.suffix(2) == ["move sample://call-r2", #"send hearth.board {"t":"q"}"#])
        let rect = ##"{"t":"e","els":[{"id":"a","type":"rectangle","version":1,"versionNonce":3,"x":0,"y":0,"width":40,"height":20,"strokeColor":"#1e1e1e","index":"a0"}]}"##
        media.received?(CallTopic.board, Array(rect.utf8), "web-4")
        #expect(call.board.scene?.shapes.map(\.kind) == ["rectangle"] && call.board.isOpen)
        media.received?(CallTopic.say, Array(#"{"text":"Two minutes"}"#.utf8), "web-4")
        #expect(call.said.isEmpty)
        media.received?(CallTopic.say, Array(#"{"text":"Two minutes"}"#.utf8), nil)
        #expect(call.said == ["Two minutes"])
        talk.breakoutRoom = 0
        await call.followBreakouts()
        #expect(call.breakoutRoom == 0 && call.board.scene == nil && !call.board.isOpen && call.breakoutEnds == nil)
        #expect(media.log.suffix(2) == ["move sample://call-r0", #"send hearth.board {"t":"q"}"#])
    }

    /// The whiteboard drawn on here: it opens for everyone, and by itself
    /// when someone else opens it, but not again once left; a line goes to
    /// the room and its erasing after it; who came in first hands the board
    /// to one who asks; a failed Save says so, and a second goes over the
    /// first.
    @Test func theBoardIsDrawnOnAndKept() async throws {
        let media = FakeMedia()
        let talk = samples()
        let call = CallModel(talk: talk, media: media, roomId: 17, title: "Workshop", video: false)
        await call.start()
        let board = call.board
        func sent() -> [String] { Array(media.log.filter { $0.hasPrefix("send hearth.board") }.dropFirst()) }
        func until(_ what: String, _ done: () -> Bool) async throws {
            for _ in 0..<500 where !done() { try await Task.sleep(for: .milliseconds(10)) }
            #expect(done(), "\(what)")
        }
        board.open()
        #expect(board.isOpen)
        try await until("opened for everyone") { sent() == [#"send hearth.board {"t":"o"}"#] }
        board.down(BoardPoint(x: 0, y: 0))
        board.move([BoardPoint(x: 20, y: 0), BoardPoint(x: 60, y: 0)], reach: 5)
        #expect(board.drawing?.points.count == 3)
        board.up()
        #expect(board.drawing == nil && board.scene?.shapes.map(\.kind) == ["freedraw"])
        try await until("the line is sent") { sent().last.map { $0.contains(#""freedraw""#) && $0.contains(#""isDeleted":false"#) } ?? false }

        media.received?(CallTopic.board, Array(#"{"t":"q"}"#.utf8), "web-4")
        try await until("the board is handed over, and that it is open") {
            sent().last == #"send hearth.board {"t":"o"} to web-4"# && sent().dropLast().last.map { $0.contains(#"{"t":"s""#) && $0.hasSuffix(" to web-4") } ?? false
        }
        media.isFirst = false
        let before = sent().count
        media.received?(CallTopic.board, Array(#"{"t":"q"}"#.utf8), "web-4")
        try await Task.sleep(for: .milliseconds(50))
        #expect(sent().count == before)

        board.tool = .eraser
        board.down(BoardPoint(x: 30, y: -20))
        board.move([BoardPoint(x: 30, y: 20)], reach: 5)
        board.up()
        #expect(board.scene?.shapes.isEmpty == true)
        try await until("the erasing is sent") { sent().last?.contains(#""isDeleted":true"#) ?? false }

        board.tool = .text
        board.down(BoardPoint(x: 5, y: 5))
        board.up()
        #expect(board.writing == BoardPoint(x: 5, y: 5))
        board.write("Ideas")
        #expect(board.scene?.shapes.map(\.text) == ["Ideas"])

        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        await board.save { _ in file }
        #expect(board.said == "The whiteboard could not be saved")
        for _ in 0..<2 {
            await board.save { _ in
                try Data("png".utf8).write(to: file)
                return file
            }
        }
        #expect(talk.boardsSaved == [nil, "/Talk/Whiteboard.excalidraw.png"])
        #expect(board.said == "Whiteboard saved" && !FileManager.default.fileExists(atPath: file.path))
        await call.hangUp()
    }

    /// Who opened the board last closes it for everyone; anyone else only
    /// leaves it. Closed, a stroke still under way is taken in and brings
    /// nothing back, only opening it does. The call's end tells nobody.
    @Test func theBoardClosesForEveryoneWithWhoOpenedIt() async throws {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 17, title: "Workshop", video: false)
        await call.start()
        let board = call.board
        let o = #"{"t":"o"}"#, c = #"{"t":"c"}"#
        func comes(_ packet: String) { media.received?(CallTopic.board, Array(packet.utf8), "web-4") }
        func box(_ id: String) -> String {
            ##"{"t":"e","els":[{"id":"\##(id)","type":"rectangle","version":1,"versionNonce":3,"x":0,"y":0,"width":40,"height":20,"strokeColor":"#1e1e1e","index":"a0"}]}"##
        }
        func sent() -> [String] {
            media.log.filter { $0.hasPrefix("send hearth.board ") }.dropFirst().map { String($0.dropFirst("send hearth.board ".count)) }
        }
        /// What was sent once it is as much as `want`, and a little after.
        func settled(_ want: [String]) async throws {
            for _ in 0..<500 where sent().count < want.count { try await Task.sleep(for: .milliseconds(10)) }
            try await Task.sleep(for: .milliseconds(50))
            #expect(sent() == want)
        }

        board.open()
        try await settled([o])
        board.close()
        #expect(!board.isOpen)
        try await settled([o, c])
        comes(box("a"))
        #expect(!board.isOpen, "a stroke under way does not reopen it")
        board.open()
        try await settled([o, c, o])
        #expect(board.scene?.shapes.count == 1, "the drawing stayed")

        // Closed and opened by somebody else: it is theirs to close.
        comes(c)
        comes(o)
        board.close()
        try await settled([o, c, o])
        comes(box("b"))
        #expect(!board.isOpen, "it stays away once left")
        comes(c)
        comes(o)
        #expect(board.isOpen, "opened again for everyone")
        board.tool = .text
        board.down(BoardPoint(x: 5, y: 5))
        comes(c)
        #expect(!board.isOpen && board.writing == nil && board.scene?.shapes.count == 2)

        board.open()
        try await settled([o, c, o, o])
        await call.hangUp()
        try await settled([o, c, o, o])
    }

    /// A screen someone else starts to share takes the board's place, on
    /// this device alone; one already shared does not keep the board away,
    /// nor does the same one told again or after a reconnect.
    @Test func aSharedScreenTakesTheBoardsPlaceOnce() async throws {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 17, title: "Workshop", video: false)
        await call.start()
        let board = call.board
        func closings() -> Int { media.log.filter { $0.contains(#"{"t":"c"}"#) }.count }
        board.open()
        media.changed?(.shares(["TR_1"]))
        #expect(!board.isOpen)
        board.open()
        #expect(board.isOpen, "its button brings it back")
        media.changed?(.shares(["TR_1"]))
        media.changed?(.shares([]))
        media.changed?(.shares(["TR_1"]))
        #expect(board.isOpen, "the same share after a reconnect")
        media.changed?(.shares(["TR_1", "TR_2"]))
        #expect(!board.isOpen, "another person's share")
        try await Task.sleep(for: .milliseconds(50))
        #expect(closings() == 0, "nobody is told")
        for packet in [#"{"t":"c"}"#, #"{"t":"o"}"#] { media.received?(CallTopic.board, Array(packet.utf8), "web-4") }
        #expect(board.isOpen, "the newest: the board opened after the share")
        await call.hangUp()
    }

    @Test func aVideoCallJoinsWithTheCameraAndCountsFromTheOtherSide() async {
        let media = FakeMedia()
        var clock = talkNow
        let call = CallModel(talk: samples(), media: media, roomId: 5, title: "Ada Okafor", video: true, now: { clock })
        await call.start()
        #expect(call.phase == .calling && media.log == ["connect 905 mic=true cam=true key=32", "speaker true", #"send hearth.board {"t":"q"}"#])
        media.changed?(.remote(present: true, video: true))
        #expect(call.remoteVideo && call.phase == .active(since: talkNow))
        clock = talkNow.addingTimeInterval(768)
        #expect(call.elapsed(at: clock) == "12:48")
        await call.toggleMuted()
        call.toggleSpeaker()
        await call.switchCamera()
        call.keyChanged(callId: 905, key: [1], index: 2)
        call.keyChanged(callId: 1, key: [1], index: 3)
        await call.hangUp()
        #expect(media.log.suffix(5) == ["mic false", "speaker false", "switch", "key 2", "leave"])
        #expect(call.phase == .ended)
    }

    @Test func reconnectingIsSaidWhileNothingArrivesAndWhileLiveKitMends() async {
        let media = FakeMedia()
        var clock = talkNow
        let call = CallModel(talk: samples(), media: media, roomId: 5, title: "Ada", video: false, now: { clock })
        await call.start()
        func at(_ s: TimeInterval, _ bytes: UInt64?) async {
            clock = talkNow.addingTimeInterval(s)
            media.bytes = bytes
            await call.checkMedia()
        }
        await at(0, 100)
        await at(1, 200)
        await at(3, 200)
        #expect(!call.reconnecting)
        await at(3.5, 200)
        #expect(call.reconnecting, "2.5 s of nothing")
        await at(4, 260)
        #expect(!call.reconnecting, "media again")
        await at(10, nil)
        await at(20, nil)
        #expect(!call.reconnecting, "nothing expected: never said")
        media.changed?(.reconnecting(true))
        #expect(call.reconnecting)
        media.changed?(.reconnecting(false))
        #expect(!call.reconnecting)
        await call.hangUp()
        #expect(!call.reconnecting)
    }

    @Test func aGroupCallKeepsPlacesAndBringsTheSpeakerToTheFirstPage() async {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 1, title: "Family", video: false)
        await call.start()
        let five = (1...5).map { CallPerson(id: "p\($0)", name: "P\($0)", video: false) }
        media.changed?(.people(five))
        #expect(call.people.map(\.id) == ["p1", "p2", "p3", "p4", "p5"])
        // p5 (page two) speaks: on page one now, in the place of who spoke
        // longest ago (p2 spoke, the others never: p1, the first of them).
        let spoke = five.map { p in
            p.id == "p2" ? CallPerson(id: p.id, name: p.name, video: false, lastSpokeAt: talkNow)
                : p.id == "p5" ? CallPerson(id: p.id, name: p.name, video: false, speaking: true, lastSpokeAt: talkNow.addingTimeInterval(9))
                : p
        }
        media.changed?(.people(spoke))
        #expect(call.people.map(\.id) == ["p5", "p2", "p3", "p4", "p1"])
        #expect(CallGrid.pages(call.people).map { $0.map(\.id) } == [["p5", "p2", "p3", "p4"], ["p1"]])
        // Someone leaves, someone comes: the rest keep their places.
        media.changed?(.people(spoke.filter { $0.id != "p3" } + [CallPerson(id: "p6", name: "P6", video: true)]))
        #expect(call.people.map(\.id) == ["p5", "p2", "p4", "p1", "p6"])
    }

    @Test func mediaStandsStillAfterTwoAndAHalfSeconds() {
        var s = StallWatch()
        // Each sample in turn, then what they said (a mutating call cannot
        // sit inside #expect).
        let samples: [(UInt64?, TimeInterval)] = [(100, 0), (100, 2.4), (100, 2.5), (101, 2.6), (nil, 9), (101, 9.5), (101, 11.9), (101, 12)]
        var said: [Bool] = []
        for (bytes, at) in samples { said.append(s.sample(bytes, at: talkNow.addingTimeInterval(at))) }
        #expect(said == [false, false, true, false, false, false, false, true])
    }

    @Test func theCallEndingForEveryoneEndsIt() async {
        let media = FakeMedia()
        media.reportsLeaving = true
        let talk = samples()
        let call = CallModel(talk: talk, media: media, roomId: 5, title: "Ada", video: false)
        await call.answer(callId: 77)
        await call.callChanged(callId: 77, active: false)
        #expect(call.phase == .ended && media.log.last == "leave")
        // Over already: Hearth is not told of a hang-up, only forgotten here.
        #expect(talk.hungUp.isEmpty && talk.left == [77])
    }

    /// A host of a group's call ends it for everyone: offered from the
    /// plan, over at once here (no hang-up besides); never offered in a
    /// direct chat; a refusal takes it away and the call goes on.
    @Test func aHostEndsAGroupCallForEveryone() async {
        let talk = samples()
        let call = CallModel(talk: talk, media: FakeMedia(), roomId: 1, title: "Family", video: false)
        await call.start()
        #expect(call.mayEndForEveryone)
        let id = call.callId
        await call.endForEveryone()
        #expect(call.phase == .ended && call.endedHere)
        #expect(talk.endedForAll == [id].compactMap { $0 } && talk.hungUp.isEmpty)

        let direct = CallModel(talk: samples(), media: FakeMedia(), roomId: 2, title: "Ada", video: false)
        direct.direct = true
        await direct.start()
        #expect(!direct.mayEndForEveryone)

        let refusing = samples()
        refusing.mayEndCalls = false
        let refused = CallModel(talk: refusing, media: FakeMedia(), roomId: 1, title: "Family", video: false)
        await refused.start()
        await refused.endForEveryone()
        #expect(!refused.mayEndForEveryone && refused.phase != .ended)
    }

    /// Not ended for want of Hearth: the call goes on, said, and the button
    /// stays for another try.
    @Test func anEndForEveryoneThatFailedIsSaid() async {
        let talk = samples()
        let call = CallModel(talk: talk, media: FakeMedia(), roomId: 1, title: "Family", video: false)
        await call.start()
        talk.endFails = CoreError.Offline
        await call.endForEveryone()
        #expect(call.problem != nil && call.phase != .ended && call.mayEndForEveryone)
        call.problemSaid()
        talk.endFails = nil
        await call.endForEveryone()
        #expect(call.problem == nil && call.phase == .ended)
    }

    /// A microphone that could not be turned off is shown on, and said.
    @Test func aMuteThatFailedIsNotShownAsMuted() async {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 2, title: "Ada", video: false)
        await call.start()
        media.turnsOff = false
        await call.toggleMuted()
        #expect(!call.muted && call.problem == "Could not mute")
        call.problemSaid()
        media.turnsOff = true
        await call.toggleMuted()
        #expect(call.muted && call.problem == nil)
    }

    /// The same for the camera.
    @Test func aCameraThatDidNotTurnOffIsNotShownAsOff() async {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 2, title: "Ada", video: true)
        await call.start()
        media.turnsOff = false
        await call.toggleCamera()
        #expect(call.camera && call.problem == "Could not turn the camera off")
        call.problemSaid()
        media.turnsOff = true
        await call.toggleCamera()
        #expect(!call.camera && call.problem == nil)
    }

    /// Ended from elsewhere (Hearth's word, a lost connection), the screen
    /// says so before it closes; the person's own hang-up closes at once.
    @Test func anEndFromElsewhereIsNotThePersonsOwn() async {
        let call = CallModel(talk: samples(), media: FakeMedia(), roomId: 2, title: "Ada", video: false)
        await call.answer(callId: 77)
        await call.callChanged(callId: 77, active: false)
        #expect(call.phase == .ended && !call.endedHere)
        let own = CallModel(talk: samples(), media: FakeMedia(), roomId: 2, title: "Ada", video: false)
        await own.answer(callId: 78)
        await own.hangUp()
        #expect(own.endedHere)
    }

    /// The other side gone from a live call for a while (a network drop)
    /// leaves it live with its clock: never "Calling" again, never 0:00.
    @Test func theOtherSideGoneForAWhileKeepsTheCallLive() async {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 5, title: "Ada", video: false)
        await call.answer(callId: 77)
        media.changed?(.remote(present: true, video: false))
        guard case .active(let since) = call.phase else { Issue.record("not live: \(call.phase)"); return }
        media.changed?(.remote(present: false, video: false))
        #expect(call.phase == .active(since: since))
        media.changed?(.remote(present: true, video: false))
        #expect(call.phase == .active(since: since))
    }

    /// A camera that cannot start leaves the call going with the camera
    /// shown off (the video button), never ends it.
    @Test func aCameraThatFailsIsShownOff() async {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 5, title: "Ada", video: true)
        await call.answer(callId: 77)
        #expect(call.camera)
        media.changed?(.cameraFailed)
        #expect(!call.camera && call.phase != .ended)
    }

    /// Hearth's own words stand when it refused, and trying again is not
    /// offered: the call is over.
    @Test func aRefusedAnswerSaysHearthsWords() async {
        let talk = samples()
        talk.refusal = CoreError.Refused(status: 404, code: "talk_no_call", message: "That call has ended")
        let call = CallModel(talk: talk, media: FakeMedia(), roomId: 5, title: "Ada", video: false)
        await call.answer(callId: 77)
        #expect(call.phase == .ended && call.error == "That call has ended" && !call.failed)
    }

    /// A microphone or camera that is not allowed leaves the call on, its
    /// buttons telling the truth. It is turned on once allowed, and only
    /// Settings help after a refusal.
    @Test func devicesNotAllowedLeaveTheCallOnAndAreAskedForAgain() async {
        let media = FakeMedia()
        media.microphone = .unasked
        media.cameraAccess = .refused
        media.connecting = { [weak media] in media?.changed?(.notAllowed(.microphone)) }
        let call = CallModel(talk: samples(), media: media, roomId: 5, title: "Ada", video: false)
        await call.answer(callId: 77)
        #expect(call.phase == .calling && call.muted && call.trouble == .microphoneNotAllowed)
        media.microphone = .allowed
        #expect(await call.askAgain())
        #expect(!call.muted && call.trouble == nil && media.log.last == "mic true")
        await call.toggleCamera()
        #expect(!call.camera && call.trouble == .cameraNotAllowed)
        #expect(await !call.askAgain())
        #expect(call.phase == .calling)
        await call.hangUp()
    }

    @Test func aMicrophoneThatFailsIsTriedAgainWithTheSound() async {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 5, title: "Ada", video: false)
        await call.answer(callId: 77)
        media.changed?(.microphoneFailed)
        #expect(call.muted && call.trouble == .noSound && call.phase != .ended)
        await call.resumeMicrophone()
        #expect(!call.muted && call.trouble == nil && media.log.last == "mic true")
        // Muted by the person: a retry of the sound alone leaves it so.
        await call.toggleMuted()
        call.sound(missing: true)
        await call.resumeMicrophone()
        #expect(call.muted && call.trouble == nil)
        await call.hangUp()
    }

    /// Hanging up reaches Hearth though leaving LiveKit reports the room
    /// gone: Maintainer's call of 2026-12-13 never told Hearth (the report,
    /// taken for a lost connection, forgot the call first), and the other
    /// side was left waiting for him to come back.
    @Test func hangingUpTellsHearthFirst() async {
        let media = FakeMedia()
        media.reportsLeaving = true
        let talk = samples()
        let call = CallModel(talk: talk, media: media, roomId: 5, title: "Ada", video: false)
        await call.answer(callId: 77)
        await call.hangUp()
        #expect(call.phase == .ended && media.log.last == "leave")
        #expect(talk.hungUp == [77] && talk.left.isEmpty)
    }
}

@MainActor
struct AttachModelTests {
    @Test func photosAreNumberedInTheOrderTapped() {
        let attach = AttachModel(recent: ["sunset", "food", "mountains"])
        attach.toggle("food")
        attach.toggle("sunset")
        #expect(attach.number(of: "food") == 1 && attach.number(of: "sunset") == 2 && attach.canSend)
        attach.toggle("food")
        #expect(attach.number(of: "sunset") == 1 && attach.number(of: "food") == nil)
        attach.show(recent: ["mountains"])
        #expect(!attach.canSend)
    }
}

@MainActor
struct TalkAppModelTests {
    func app(_ core: FakeCore, _ talk: FakeTalk) -> TalkAppModel {
        TalkAppModel(core: core, coreEvents: CoreEvents().stream) { _ in (talk, talk.events) }
    }

    @Test func opensOverTheSessionHearthKept() {
        let core = FakeCore()
        core.kept = account()
        let talk = samples()
        let model = app(core, talk)
        #expect(model.session.account != nil && model.list?.pinned.count == 3 && model.unread == 4)
    }

    @Test func aReappearingChatReceivesUpdatesOnlyForItsOwnSession() throws {
        let core = FakeCore()
        core.kept = account()
        let model = app(core, samples())
        let hidden = try #require(model.open(chat: 3))
        hidden.draft = "Half written"
        model.closed(chat: hidden)
        #expect(model.chat == nil)
        let back = try #require(model.open(chat: 3, resuming: hidden))
        #expect(model.chat === hidden && back.draft == "Half written")
        model.closed(chat: back)
        let next = try #require(model.open(chat: 3))
        model.closed(chat: hidden) // A late disappearance of the older view.
        #expect(model.chat === next && next !== hidden)
        let other = app(core, samples())
        let separate = try #require(other.open(chat: 3, resuming: hidden))
        #expect(separate !== hidden && separate.draft.isEmpty)
    }

    @Test(.timeLimit(.minutes(1))) func hearthsSignOutEndsTalksSession() async throws {
        let core = FakeCore()
        core.kept = account()
        core.restored = Restored(account: account(), offline: false)
        let events = CoreEvents()
        let talk = samples()
        let model = TalkAppModel(core: core, coreEvents: events.stream) { _ in (talk, talk.events) }
        let run = Task { await model.run() }
        defer { run.cancel() }
        // Hearth's app signed out: Talk's handed-over session answers 401,
        // which the core reports as signed_out.
        events.signedOut()
        // Waited for on the model's state, not a clock: the event goes
        // through the run loop's task, which a busy machine starts late
        // (a 2 s wait ran out once in twenty runs on the test machine).
        await observed { model.session.account == nil && model.list == nil && model.talk == nil }
        #expect(model.list == nil && model.talk == nil)
    }

    @Test func theVoipTokenIsRegisteredAndCallPushesRing() async throws {
        let core = FakeCore()
        core.kept = account()
        let talk = samples()
        let model = app(core, talk)
        await model.received(pushToken: "ab12", environment: "development")
        #expect(talk.pushTokens == ["development:ab12"])
        var rang: [IncomingCall] = []
        var ended: [Int64] = []
        model.onIncoming = { rang.append($0) }
        model.onRingEnded = { id, _ in ended.append(id) }
        model.pushed(PushedCall(roomId: 5, callId: 40, callerName: "Ada Okafor", video: true, state: .ring))
        #expect(model.incoming?.callId == 40 && rang.count == 1)
        model.pushed(PushedCall(roomId: 5, callId: 40, callerName: "Ada Okafor", video: true, state: .answered))
        #expect(model.incoming == nil && ended == [40])
    }

    /// The alert token for notifications of new messages is registered as
    /// it comes, beside the VoIP token.
    @Test func theChatTokenIsRegistered() async throws {
        let core = FakeCore()
        core.kept = account()
        let talk = samples()
        let model = app(core, talk)
        await model.received(chatToken: "cd34", environment: "production")
        #expect(talk.chatTokens == ["production:cd34"] && talk.pushTokens.isEmpty)
    }

    @Test func aRingStopsOnTheLiveStreamsWordAndByItself() async throws {
        let core = FakeCore()
        core.kept = account()
        let talk = samples()
        let model = app(core, talk)
        var ended: [Int64] = []
        model.onRingEnded = { id, _ in ended.append(id) }
        // Answered on another device: the live stream says so (a lost
        // push then changes nothing).
        talk.events.yield(.callIncoming(IncomingCall(callId: 51, roomId: 5, callerId: 11, callerName: "Ada Okafor", video: false)))
        try await until { model.incoming != nil }
        talk.events.yield(.ringStopped(roomId: 5, callId: 51))
        try await until { model.incoming == nil }
        #expect(ended == [51])
        // Nobody stops it: it ends by itself after ringFor (45 s; short here).
        model.ringFor = .milliseconds(200)
        model.pushed(PushedCall(roomId: 1, callId: 52, callerName: "Mum", video: false, state: .ring))
        #expect(model.incoming?.callId == 52)
        try await until { model.incoming == nil }
        #expect(ended == [51, 52])
        // Answered here: the timer goes with the ring.
        model.pushed(PushedCall(roomId: 1, callId: 53, callerName: "Mum", video: false, state: .ring))
        await model.answer(media: FakeMedia())
        try await Task.sleep(for: .milliseconds(400))
        #expect(ended == [51, 52])
        #expect(model.call != nil)
    }

    @Test func aCallComingInIsToldAndCanBeAnswered() async throws {
        let core = FakeCore()
        core.kept = account()
        let talk = samples()
        let model = app(core, talk)
        var told: [IncomingCall] = []
        model.onIncoming = { told.append($0) }
        let invite = IncomingCall(callId: 31, roomId: 5, callerId: 11, callerName: "Ada Okafor", video: true)
        talk.events.yield(.callIncoming(invite))
        try await until { model.incoming != nil }
        #expect(told == [invite])
        let media = FakeMedia()
        await model.answer(media: media)
        #expect(model.incoming == nil && model.call?.title == "Ada Okafor" && media.log.first == "connect 31 mic=true cam=true key=32")
    }

    @Test func aSecondRingCannotChangeWhomThePersonAnswers() async {
        let core = FakeCore()
        core.kept = account()
        let model = app(core, samples())
        var rang: [Int64] = []
        model.onIncoming = { rang.append($0.callId) }
        let first = PushedCall(roomId: 5, callId: 31, callerName: "Ada", video: false, state: .ring)
        let other = PushedCall(roomId: 1, callId: 32, callerName: "Mum", video: true, state: .ring)
        model.pushed(first)
        model.pushed(first)
        model.pushed(other)
        await model.startCall(roomId: 1, title: "Family", video: true, media: FakeMedia())
        #expect(rang == [31] && model.incoming?.callId == 31 && model.call == nil)
        await model.answer(media: FakeMedia())
        #expect(model.call?.callId == 31 && model.incoming == nil)
        await model.call?.hangUp()
    }

    /// Back, then the chat again: the words are there. Another chat has
    /// its own, and signing out forgets them.
    @Test func wordsNotSentWaitInTheirChat() throws {
        let core = FakeCore()
        core.kept = account()
        let model = app(core, samples())
        let first = try #require(model.open(chat: 3))
        first.draft = "Half written"
        model.closed(chat: first)
        #expect(try #require(model.open(chat: 5)).draft.isEmpty)
        let again = try #require(model.open(chat: 3))
        #expect(again !== first && again.draft == "Half written")
        again.draft = ""
        model.closed(chat: again)
        #expect(try #require(model.open(chat: 3)).draft.isEmpty)
    }

    /// Hung up here, a direct call is over: the chat does not offer to join
    /// it while Hearth's word of that is on its way. A group's goes on.
    @Test func aDirectCallHungUpHereIsNotOfferedAgain() async throws {
        for (room, over) in [(Int64(5), true), (Int64(1), false)] {
            let core = FakeCore()
            core.kept = account()
            let model = app(core, samples())
            await model.startCall(roomId: room, title: "Ada", video: false, media: FakeMedia())
            let call = try #require(model.call)
            await call.hangUp()
            #expect(model.hungUp.contains(try #require(call.callId)) == over)
        }
    }

    /// A message told before its key says that it is on its way, in the chat
    /// and in the list, and not that it cannot be read.
    @Test func aMessageBeforeItsKeyIsWaitedFor() throws {
        #expect(CoreTalk.body(.waiting) == .waiting && CoreTalk.kind(.waiting) == .waiting)
        let chat = Chat(id: 1, kind: .direct, name: "Ada", picture: 0,
                        last: Preview(kind: .waiting, text: ""), lastAtMs: 1, unread: 0)
        guard case .message(_, _, let text, _) = ChatListModel.line(chat) else { Issue.record("no line"); return }
        #expect(text == "Waiting for this message")
    }

    @Test func hearthsLinksNameTheirChat() {
        #expect(TalkAppModel.chat(in: URL(string: "hearthtalk:///talk/r/42")!) == 42)
        #expect(TalkAppModel.chat(in: URL(string: "https://hearth.example/talk/r/7?x=1")!) == 7)
        for other in ["hearthtalk://handoff", "hearthtalk:///talk", "hearthtalk:///talk/r/x", "https://hearth.example/meet/abc"] {
            #expect(TalkAppModel.chat(in: URL(string: other)!) == nil)
        }
    }

    /// The icon is told the count at sign-in though it is none: an old
    /// number stood there otherwise.
    @Test func theIconIsToldEvenWhenNothingIsUnread() {
        let core = FakeCore()
        let talk = FakeTalk(generated: 1)
        let model = app(core, talk)
        var told: [UInt32] = []
        model.onUnread = { told.append($0) }
        core.kept = account()
        model.session.onSignedIn(account(), true)
        #expect(told == [0])
    }

    @Test func aRefusedRingLetsTheNextCallThrough() {
        let core = FakeCore()
        core.kept = account()
        let model = app(core, samples())
        model.pushed(PushedCall(roomId: 5, callId: 31, callerName: "Ada", video: false, state: .ring))
        model.ringStopped(31)
        model.pushed(PushedCall(roomId: 1, callId: 32, callerName: "Mum", video: true, state: .ring))
        model.ringStopped(31)
        #expect(model.incoming?.callId == 32)
    }
}

/// Plan section 1's budgets, over the sample service: the models' own
/// share of each (the core's is held by its own tests, plan 8). The
/// samples are made off the main actor, which the other suites' tests
/// share (their short waits must not wait on 10,000 messages being made).
@MainActor
struct TalkBudgetTests {
    nonisolated static func made(_ rooms: Int, _ messages: Int) async -> FakeTalk {
        await Task.detached { FakeTalk(generated: rooms, messagesPerRoom: messages, now: talkNow) }.value
    }

    @Test func theListOf200ChatsFromTheStoreUnder100ms() async {
        let talk = await Self.made(200, 1)
        let t = ContinuousClock().measure { _ = ChatListModel(talk: talk, time: talkTime, now: { talkNow }) }
        #expect(t < .milliseconds(100), "list: \(t)")
    }

    @Test func aChatsLast50MessagesUnder100ms() async {
        let talk = await Self.made(1, 10_000)
        let t = ContinuousClock().measure { _ = ChatModel(talk: talk, roomId: 1, time: talkTime, now: { talkNow }) }
        #expect(t < .milliseconds(100), "chat: \(t)")
    }

    @Test func aSendShownUnder16ms() async {
        let talk = await Self.made(1, 50)
        let chat = ChatModel(talk: talk, roomId: 1, time: talkTime, now: { talkNow })
        chat.draft = "Hello"
        let t = ContinuousClock().measure { chat.send() }
        #expect(t < .milliseconds(16), "send: \(t)")
    }
}

@MainActor
struct TalkFormattingTests {
    @Test func clocksAndInitials() {
        #expect(Durations.clock(ms: 42_000) == "0:42")
        #expect(Durations.clock(seconds: 768) == "12:48")
        #expect(Durations.clock(seconds: 3723) == "1:02:03")
        #expect(Initials.of("Sam Adeyemi") == "SA" && Initials.of("Design team") == "DT" && Initials.of("") == "?")
        #expect([4, 21, 2, 7].map { Initials.tone(id: Int64($0)) } == [0, 1, 2, 3])
    }

    @Test func dayLabels() {
        let ms = { (d: Int) in ChatTime.ms(talkCalendar.date(byAdding: .day, value: -d, to: talkNow)!) }
        #expect(talkTime.dayLabel(ms(0), now: talkNow) == "Today")
        #expect(talkTime.dayLabel(ms(1), now: talkNow) == "Yesterday")
        #expect(talkTime.dayLabel(ms(3), now: talkNow) == "Monday")
        #expect(talkTime.dayLabel(ms(30), now: talkNow) == "3 November")
    }
}

/// A chat's details, Find in chat and the Copilot's draft over the sample
/// chats (FakeTalk).
@MainActor
struct DetailsTests {
    @Test func mutingRenamingAndMembersChangeTheChat() async {
        let talk = samples()
        let group = try! talk.rooms().first { $0.kind == .group }!
        let d = DetailsModel(talk: talk, roomId: group.id)
        await d.load()
        #expect(d.owning)
        await d.setMuted(true)
        #expect(d.chat?.muted == true)
        await d.setAbout(name: "Book club", description: "")
        #expect(d.chat?.name == "Book club")
        let before = d.members.count
        let newcomer = Samples.people.first { p in !d.members.contains { $0.userId == p.userId } }!
        await d.add(newcomer)
        #expect(d.members.count == before + 1)
        await d.remove(d.members.first { $0.userId == newcomer.userId }!)
        #expect(d.members.count == before)
    }

    @Test func sendLaterTimes() {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "Africa/Lagos")!
        func d(_ day: Int, _ h: Int, _ m: Int = 0) -> Date { cal.date(from: DateComponents(year: 2026, month: 12, day: day, hour: h, minute: m))! }
        // Tuesday 10:00: today 18:00, tomorrow 9:00, Monday 9:00.
        #expect(LaterPreset.presets(now: d(8, 10), calendar: cal) == [.today(d(8, 18)), .tomorrow(d(9, 9)), .monday(d(14, 9))])
        // After 17:00 no later today; on a Sunday tomorrow is Monday, once.
        #expect(LaterPreset.presets(now: d(8, 17, 30), calendar: cal).count == 2)
        #expect(LaterPreset.presets(now: d(13, 20), calendar: cal) == [.tomorrow(d(14, 9))])
    }

    @Test func scheduledChangedAndSent() async {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        chat.draft = "Happy birthday!"
        await chat.schedule(at: Date.now.addingTimeInterval(3600))
        #expect(chat.draft.isEmpty && chat.scheduledFor != nil)
        #expect(try! talk.room(id: 5)?.scheduled == 1)
        let list = LaterModel(talk: talk, roomId: 5)
        await list.load()
        let l = list.items!.first!
        #expect(l.text == "Happy birthday!")
        await list.edit(l.id, text: "Happy birthday, Ada!", at: nil)
        #expect(list.items?.first?.text == "Happy birthday, Ada!")
        await list.sendNow(l.id)
        #expect(list.items?.isEmpty == true)
        #expect(try! talk.messages(roomId: 5, beforeSeq: nil, limit: 100).contains { if case .text("Happy birthday, Ada!") = $0.body { true } else { false } })
    }

    /// Words Hearth would not send later come back before what was written
    /// meanwhile, and wait while another message is being edited.
    @Test func refusedWordsOverwriteNothingNewer() async {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        talk.beforeLater = { [weak chat] in
            chat?.draft = "Are you there?"
            throw CoreError.Offline
        }
        chat.draft = "Happy birthday!"
        await chat.schedule(at: Date.now.addingTimeInterval(3600))
        #expect(chat.draft == "Happy birthday!\nAre you there?" && chat.error != nil)

        let own = chat.items.compactMap { item -> ChatMessage? in
            guard case .message(let m) = item, case .text = m.message.body, m.message.own, m.message.seq > 0 else { return nil }
            return m.message
        }.first
        guard let own else { Issue.record("no message of one's own"); return }
        talk.beforeLater = { [weak chat] in
            chat?.edit(own)
            throw CoreError.Offline
        }
        chat.draft = "Happy birthday!"
        await chat.schedule(at: Date.now.addingTimeInterval(3600))
        guard case .text(let was) = own.body else { return }
        #expect(chat.draft == was && chat.editing?.key == own.key)
        chat.cancelEdit()
        #expect(chat.draft == "Happy birthday!")
    }

    @Test func findingAndDrafting() async {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        chat.finding = "SUNSET"
        #expect(chat.found.map(\.key) == ["a3"])
        chat.finding = nil
        #expect(chat.found.isEmpty)
        guard case .message(let theirs) = chat.items.first(where: { if case .message(let m) = $0 { !m.message.own } else { false } }) else { return }
        await chat.draft(theirs.message)
        #expect(chat.draft == "Sounds good, see you then." && chat.replyingTo?.key == theirs.message.key)
    }
}
