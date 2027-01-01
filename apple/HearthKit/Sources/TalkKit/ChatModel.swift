// One chat: its messages grouped for drawing (day separators, runs of one
// sender), the draft and the reply being written, and what a long press
// or a swipe on a bubble does.

import Foundation
import HearthCore
import HearthKit
import Observation

/// A line of the chat's column.
public enum ChatItem: Sendable, Equatable, Identifiable {
    /// A day's name, centred ("Today").
    case day(String, at: Int64)
    case message(MessageItem)

    public var id: String {
        switch self {
        case .day(_, let at): "day-\(at)"
        case .message(let m): m.message.key
        }
    }
}

/// A message with where it stands in its run. A run is one sender's
/// messages close in time: they sit tight, only the last has the bubble's
/// tail, and in a group the sender's name stands once at its head and
/// their picture once at its foot (docs/design.md, Hearth Talk, "Bubbles").
public struct MessageItem: Sendable, Equatable {
    public let message: ChatMessage
    /// The first of its run (the gap above is wider).
    public let startsRun: Bool
    /// The last of its run: its bubble has the tail.
    public let endsRun: Bool
    /// The time in the bubble.
    public let time: String
    /// The message's own words (MessageBody.words) as the blocks to draw,
    /// read once (ChatModel's cache) rather than at every drawing; empty
    /// for a message with no words of its own.
    public let blocks: [MessageBlock]
    /// The chat is a group: others' bubbles stand beside a column for
    /// their senders' pictures.
    public let inGroup: Bool
    /// A voice note's words as this device recognised them (empty: none
    /// heard; nil: not transcribed), and whether it is recognising them
    /// now. They are part of the line, not read beside it: the chat's
    /// column measures a line once per item, so everything that changes
    /// a line's height must change its item (a transcript that came after
    /// the measuring drew past its line, over the lines around it).
    public let transcript: String?
    public let transcribing: Bool

    public init(message: ChatMessage, startsRun: Bool, endsRun: Bool, time: String, blocks: [MessageBlock], inGroup: Bool,
                transcript: String? = nil, transcribing: Bool = false) {
        self.message = message
        self.startsRun = startsRun
        self.endsRun = endsRun
        self.time = time
        self.blocks = blocks
        self.inGroup = inGroup
        self.transcript = transcript
        self.transcribing = transcribing
    }

    /// The same line with a voice note's words and their state.
    public func with(transcript: String?, transcribing: Bool) -> MessageItem {
        MessageItem(message: message, startsRun: startsRun, endsRun: endsRun, time: time, blocks: blocks, inGroup: inGroup,
                    transcript: transcript, transcribing: transcribing)
    }

    /// The bubble has the tail: the last of its run.
    public var hasTail: Bool { endsRun }
    /// A member's name stands at the head of their run in a group. (What
    /// no member wrote has its writer's line over the run instead.)
    public var showsName: Bool { inGroup && startsRun && !message.own && message.senderId > 0 }
    /// The sender's picture stands beside the last bubble of their run in
    /// a group.
    public var showsAvatar: Bool { inGroup && endsRun && !message.own }

    /// The links in the message's words, in order, each once.
    public var links: [MessageLink] {
        var seen = Set<String>()
        let spans = blocks.flatMap { $0.spans + $0.rows.flatMap { $0.flatMap { $0 } } }
        return spans.compactMap(\.link).filter { seen.insert($0.address).inserted }
    }
}

/// Messages' words read into blocks, kept by the message's key while
/// its words stay the same: a chat is read again from the store at every
/// change (a tick, a reaction), and only the messages whose words changed
/// are read by the Markdown reader again.
final class BlockCache {
    private var held: [String: (words: String, blocks: [MessageBlock])] = [:]

    func blocks(_ message: ChatMessage) -> [MessageBlock] {
        guard let words = message.body.words else { return [] }
        if let hit = held[message.key], hit.words == words { return hit.blocks }
        let blocks = MessageText.blocks(words)
        held[message.key] = (words, blocks)
        return blocks
    }
}

@MainActor
@Observable
public final class ChatModel {
    public let roomId: Int64
    /// The chat (name, peer, online); nil until it is in the store.
    public private(set) var chat: Chat?
    public private(set) var items: [ChatItem] = []
    /// Who is typing now (from the live stream).
    public private(set) var typingNames: [String] = []
    /// The field's text, whoever put it there (a kept draft, a message
    /// being changed); the person's own keys come by ``write(_:)``.
    public var draft = "" {
        didSet {
            if draft != oldValue { followLink() }
        }
    }
    /// The message being answered (the quote over the field).
    public private(set) var replyingTo: ChatMessage?
    /// One's own message whose words the field holds to change them.
    public private(set) var editing: ChatMessage?
    /// The chat's pinned messages, the newest pin first, and the one the
    /// pinned bar shows.
    public private(set) var pins: [PinnedMessage] = []
    public private(set) var pinShown = 0
    /// The messages chosen while selecting (nil: not selecting).
    public private(set) var selected: Set<String>?
    /// The root whose thread is open over the chat.
    public var thread: ChatMessage?
    /// Find in chat: the words looked for (nil: not finding).
    public var finding: String? {
        didSet { found = (finding?.isEmpty == false) ? ((try? talk.find(roomId: roomId, query: finding!)) ?? []) : [] }
    }
    /// The messages held that have them, newest first.
    public private(set) var found: [ChatMessage] = []
    /// More messages before the first shown may be on Hearth.
    public private(set) var hasOlder = true
    /// The last action's error, in the core's words.
    public private(set) var error: String?

    /// How many messages are read from the store; grows by a page as the
    /// person scrolls up.
    @ObservationIgnored private var limit: UInt32 = ChatModel.page
    @ObservationIgnored let talk: any TalkService
    @ObservationIgnored private let time: ChatTime
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private let read = BlockCache()
    @ObservationIgnored let receipt: VisibleReceipt
    /// The messages shown, by their number (a reply finds what it quotes).
    @ObservationIgnored private var bySeq: [Int64: ChatMessage] = [:]

    /// A page of messages (plan: a chat's last 50 within 100 ms).
    public static let page: UInt32 = 50
    /// Messages of one sender further apart than this start a new run.
    static let runGapMs: Int64 = 5 * 60_000

    public init(talk: any TalkService, roomId: Int64, time: ChatTime = ChatTime(), now: @escaping () -> Date = Date.init) {
        self.talk = talk
        self.roomId = roomId
        receipt = VisibleReceipt { seq in try await talk.readVisible(roomId: roomId, seq: seq) }
        self.time = time
        self.now = now
        reload()
    }

    /// The line under the name: who is typing, "online", or the group's
    /// size.
    public var status: String? {
        if let who = typingNames.first { return chat?.kind == .group ? "\(who) is typing…" : "typing…" }
        guard let chat else { return nil }
        switch chat.kind {
        case .direct: return chat.online ? "online" : nil
        case .group: return MessageText.members(chat.members)
        case .own: return nil
        }
    }

    /// Whether Send shows instead of the microphone.
    public var canSend: Bool {
        draft.contains { !$0.isWhitespace }
    }

    /// Reads the chat again from the store (synchronous).
    public func reload() {
        do {
            chat = try talk.room(id: roomId)
            if let typing = chat?.typing, typingNames.isEmpty { typingNames = typing }
            let messages = try talk.messages(roomId: roomId, beforeSeq: nil, limit: limit)
            bySeq = Dictionary(messages.lazy.filter { $0.seq > 0 }.map { ($0.seq, $0) }, uniquingKeysWith: { _, newer in newer })
            readWords(messages)
            items = Self.items(messages, time: time, now: now(), group: chat?.kind == .group, blocks: read.blocks,
                               words: words, transcribing: transcribing)
            pins = try talk.pins(roomId: roomId)
            if pinShown >= pins.count { pinShown = 0 }
            // An open thread's root follows its changes (its count).
            if let open = thread, let fresh = messages.first(where: { $0.key == open.key }) { thread = fresh }
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// Refresh the chat. The column reports which bubbles become visible.
    public func opened() async {
        if let name = try? await talk.timeZone(), !name.isEmpty, let z = TimeZone(identifier: name) { zone = z }
        do {
            try await talk.syncRoom(roomId: roomId)
            try await talk.syncPins(roomId: roomId)
        } catch CoreError.Offline {
            // What the device has is shown; nothing the person did failed.
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }

    /// The newest visible bubble, or nil while covered, scrolling or away.
    public func showing(_ sequence: Int64?) {
        receipt.show(sequence)
    }

    /// The chat list carries only the last bubble. Fetch the page as
    /// well, including edits and reactions missed during the gap.
    func resumed() async {
        receipt.refreshed()
        try? await talk.syncRoom(roomId: roomId)
        reload()
    }

    /// The message a reply quotes, when it is among those shown.
    public func quoted(by message: ChatMessage) -> ChatMessage? {
        message.replyTo.flatMap { bySeq[$0.seq] }
    }

    /// The top of the column came into view: one more page.
    public func loadOlder() async {
        guard hasOlder else { return }
        let shown = messageCount
        limit += Self.page
        reload()
        guard messageCount == shown else { return }
        // The store had no more: ask Hearth.
        do {
            hasOlder = try await talk.loadOlder(roomId: roomId)
        } catch CoreError.Offline {
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }

    /// Someone in the chat is typing (the live stream).
    public func typing(_ names: [String]) {
        typingNames = names
    }

    // MARK: Writing

    /// The person changed the field (keys, dictation, a paste): the others
    /// are told they are typing (the core throttles). Words put there by
    /// the app tell nobody: a draft kept from before, on opening its chat,
    /// showed as typing.
    public func write(_ text: String) {
        guard text != draft else { return }
        draft = text
        if !text.isEmpty { talk.typing(roomId: roomId) }
    }

    /// Another app shared `text` ("": files alone) to this chat: the words go
    /// into the field, after any there, for the person to send. What was
    /// open over the chat closes, an edit under way too.
    public func shared(_ text: String) {
        if editing != nil { cancelEdit() }
        selected = nil
        finding = nil
        thread = nil
        laterSheet = nil
        guard !text.isEmpty else { return }
        let before = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        draft = before.isEmpty ? text : "\(before)\n\(text)"
    }

    /// Sends the draft (as a reply when one is being written). The bubble
    /// shows at once (optimistic); its ticks follow.
    public func send() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        if let editing {
            attempt {
                if case .text(let was) = editing.body, was == text {} else {
                    try talk.edit(roomId: roomId, key: editing.key, text: text)
                }
                endEdit()
            }
            return
        }
        let reply = replyingTo?.key
        let card = linkPreview.flatMap { text.contains($0.url) ? $0 : nil }
        attempt {
            if let card {
                _ = try talk.sendText(roomId: roomId, text: text, replyTo: reply, preview: card)
            } else {
                _ = try talk.sendText(roomId: roomId, text: text, replyTo: reply)
            }
            draft = ""
            replyingTo = nil
        }
    }

    // MARK: Link previews (made by this device, as Telegram's and Signal's)

    /// Previews are made (the person's setting; on unless turned off).
    @ObservationIgnored public var makesPreviews = true
    /// The preview of the draft's link, shown over the field and sent
    /// with the words.
    public private(set) var linkPreview: LinkPreviewDraft?
    /// The link whose preview the person took away (not made again).
    @ObservationIgnored private var dismissedLink: String?
    @ObservationIgnored private var previewing: Task<Void, Never>?
    /// The pause after typing before the page is fetched.
    @ObservationIgnored public var previewPause: Duration = .milliseconds(600)

    /// The person took the preview away: the words go without it.
    public func dismissPreview() {
        dismissedLink = linkPreview?.url
        linkPreview = nil
        previewing?.cancel()
    }

    /// Fetches the preview of the draft's first link once typing pauses;
    /// none when the link went or the setting is off.
    private func followLink() {
        let link = makesPreviews && editing == nil ? Self.firstLink(draft) : nil
        guard link != linkPreview?.url else { return }
        previewing?.cancel()
        linkPreview = nil
        guard let link, link != dismissedLink else { return }
        previewing = Task { [weak self, talk, previewPause, draft] in
            try? await Task.sleep(for: previewPause)
            guard !Task.isCancelled else { return }
            let made = try? await talk.linkPreview(text: draft)
            guard !Task.isCancelled, let self, Self.firstLink(self.draft) == link else { return }
            self.linkPreview = made
        }
    }

    /// The draft's first https link as typed (the core finds the same).
    static func firstLink(_ text: String) -> String? {
        text.split(whereSeparator: { $0.isWhitespace || "<>\"()".contains($0) })
            .first { $0.lowercased().hasPrefix("https://") && $0.count > 8 }
            .map { String($0).trimmingCharacters(in: CharacterSet(charactersIn: ".,;:!?'")) }
    }

    /// Waits for the preview being made (tests).
    public func previewSettled() async {
        await previewing?.value
    }

    /// Send later's sheet open over the chat (a custom time, the list).
    public var laterSheet: LaterSheet?
    /// When the last message scheduled goes (said once, then cleared).
    public var scheduledFor: Date?
    /// Send later's time zone: the person's (Hearth's Settings, as the
    /// web's), the device's until it is known or when none is set.
    public private(set) var zone: TimeZone = .current
    /// A calendar in ``zone``, for Send later's times.
    public var laterCalendar: Calendar {
        var c = Calendar.current
        c.timeZone = zone
        return c
    }

    /// Has Hearth send the draft at `at` (sealed now, by the core); the
    /// field empties at once and takes the words back on a refusal, before
    /// what was written meanwhile.
    public func schedule(at: Date) async {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, editing == nil else { return }
        draft = ""
        replyingTo = nil
        do {
            let l = try await talk.schedule(roomId: roomId, text: text, atMs: Int64(at.timeIntervalSince1970 * 1000), thread: 0)
            scheduledFor = Date(timeIntervalSince1970: Double(l.atMs) / 1000)
            chat = try? talk.room(id: roomId)
        } catch {
            if editing == nil { draft = Self.lines(text, draft) } else { refused = Self.lines(refused, text) }
            self.error = CoreErrors.message(error)
        }
    }

    /// Words refused while another message was being edited: they wait for
    /// the field.
    @ObservationIgnored private var refused = ""

    private static func lines(_ first: String, _ then: String) -> String {
        [first, then].filter { $0.contains { !$0.isWhitespace } }.joined(separator: "\n")
    }

    /// An edit is over, sent or given up.
    private func endEdit() {
        editing = nil
        draft = refused
        refused = ""
    }

    /// The Copilot's draft of a reply to `message` in the field, to change
    /// and send (nothing is sent).
    public func draft(_ message: ChatMessage) async {
        do {
            let text = try await talk.draftReply(roomId: roomId, key: message.key)
            editing = nil
            replyingTo = message
            draft = text
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    // MARK: Editing, pins, selecting, threads

    /// Puts one's own message's words in the field to change them.
    public func edit(_ message: ChatMessage) {
        guard message.own, message.seq > 0, case .text(let text) = message.body else { return }
        replyingTo = nil
        editing = message
        draft = text
    }

    public func cancelEdit() {
        endEdit()
    }

    /// Pins a message for everyone in the chat, or unpins it.
    public func pin(_ message: ChatMessage, _ on: Bool) async {
        do {
            try await talk.setMessagePinned(roomId: roomId, key: message.key, on: on)
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }

    /// The pinned bar was tapped: the next pin (it wraps round).
    public func nextPin() {
        guard !pins.isEmpty else { return }
        pinShown = (pinShown + 1) % pins.count
    }

    /// Starts selecting with `message` chosen.
    public func startSelecting(_ message: ChatMessage) {
        selected = [message.key]
    }

    /// Chooses or unchooses; the last one unchosen ends selecting.
    public func toggleSelected(_ message: ChatMessage) {
        guard var now = selected else { return }
        if now.contains(message.key) { now.remove(message.key) } else { now.insert(message.key) }
        selected = now.isEmpty ? nil : now
    }

    public func endSelecting() {
        selected = nil
    }

    /// The chosen messages, in the chat's order.
    public var selectedMessages: [ChatMessage] {
        guard let keys = selected else { return [] }
        return items.compactMap { if case .message(let m) = $0, keys.contains(m.message.key) { m.message } else { nil } }
    }

    /// The chosen messages' words, one per line (with their writers in a group).
    public var selectedText: String {
        let group = chat?.kind == .group
        return selectedMessages.compactMap { m -> String? in
            guard case .text(let t) = m.body else { return nil }
            return group && !m.own ? "\(m.senderName): \(t)" : t
        }.joined(separator: "\n")
    }

    /// Deletes the chosen: for everyone where each may be, else for me.
    public func deleteSelected(forEveryone: Bool) {
        let chosen = selectedMessages
        selected = nil
        attempt {
            for m in chosen { try talk.delete(roomId: roomId, key: m.key, forEveryone: forEveryone && m.canDeleteForEveryone) }
        }
    }

    public func forwardSelected(to rooms: [Int64]) async {
        let chosen = selectedMessages
        selected = nil
        for m in chosen { await forward(m, to: rooms) }
    }

    /// Sends a photo, a video or a file picked or taken.
    public func sendFile(path: String, mime: String, name: String, width: UInt32 = 0, height: UInt32 = 0, caption: String = "") {
        let reply = replyingTo?.key
        attempt {
            _ = try talk.sendFile(roomId: roomId, path: path, mime: mime, name: name, width: width, height: height,
                                  caption: caption, replyTo: reply)
            replyingTo = nil
        }
    }

    /// A picked file that could not be read: said, as its picker is gone.
    public func notRead() {
        error = "Not sent"
    }

    /// Sends a voice note recorded (AAC in audio/mp4).
    public func sendVoice(path: String, durationMs: Int64, waveform: [UInt8]) {
        attempt { _ = try talk.sendVoice(roomId: roomId, path: path, mime: "audio/mp4", durationMs: durationMs, waveform: waveform) }
    }

    // MARK: Formatting

    /// A Format mark of the edit menu at the field's selection (UTF-16 units):
    /// the draft changes, and the selection to show comes back.
    public func format(_ mark: DraftMark, selection: Range<Int>) -> Range<Int> {
        let (text, sel) = Drafts.apply(mark, to: draft, selection: selection)
        write(text)
        return sel
    }

    // MARK: Voice notes one after another (as WhatsApp plays them)

    /// The voice note playing now (the chat keeps it in view).
    public var playingVoice: String?

    /// Whether this device has played a voice note (one's own count as played).
    public func played(_ message: ChatMessage) -> Bool {
        message.own || talk.voicePlayed(roomId: roomId, key: message.key)
    }

    /// A voice note started playing: marked played, kept in view.
    public func voiceStarted(_ message: ChatMessage) {
        playingVoice = message.key
        if !message.own { talk.markVoicePlayed(roomId: roomId, key: message.key) }
    }

    /// Playing stopped (paused, or the queue ended).
    public func voiceStopped() {
        playingVoice = nil
    }

    /// The voice note to play after `message` (the core's rule: the next
    /// message, if a voice note; never past one of another kind).
    public func nextVoice(after message: ChatMessage) -> ChatMessage? {
        let shown = items.compactMap { if case .message(let m) = $0 { m.message } else { nil } }
        let order = shown.map { m -> TalkQueueItem in
            if case .voice = m.body { TalkQueueItem(key: m.key, voice: true) } else { TalkQueueItem(key: m.key, voice: false) }
        }
        guard let key = talkNextVoice(order: order, current: message.key) else { return nil }
        return shown.first { $0.key == key }
    }

    // MARK: Voice notes' words (on this device only)

    /// The device's recognition, when it has one on the device (the
    /// Transcribe action and the setting are offered only then).
    @ObservationIgnored public var recognizer: (any VoiceRecognizer)?
    /// Voice notes are transcribed as they show, without asking (the
    /// person's setting, off unless they turned it on).
    @ObservationIgnored public var transcribesByItself = false
    /// The words of the voice notes transcribed, by message key.
    public private(set) var words: [String: String] = [:]
    /// The voice notes being transcribed now.
    public private(set) var transcribing: Set<String> = []

    /// Whether Transcribe is offered for the message.
    public func canTranscribe(_ message: ChatMessage) -> Bool {
        guard case .voice = message.body, recognizer?.available == true, message.seq > 0 || message.own else { return false }
        return words[message.key] == nil && !transcribing.contains(message.key)
    }

    /// Recognises a voice note's words on this device and keeps them in
    /// the device's cache (never sent); shown under its bubble.
    public func transcribe(_ message: ChatMessage) async {
        guard let recognizer, recognizer.available, case .voice = message.body,
              !transcribing.contains(message.key) else { return }
        transcribing.insert(message.key)
        showWords()
        defer {
            transcribing.remove(message.key)
            showWords()
        }
        do {
            let file = try await talk.attachment(roomId: roomId, key: message.key)
            let text = try await recognizer.words(of: file).trimmingCharacters(in: .whitespacesAndNewlines)
            words[message.key] = text
            talk.keepTranscript(roomId: roomId, key: message.key, text: text)
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// Reads the words kept for the voice notes shown, and transcribes
    /// the others when the setting says so (the newest first, one at a
    /// time).
    private func readWords(_ messages: [ChatMessage]) {
        var waiting: [ChatMessage] = []
        for m in messages {
            guard case .voice = m.body, words[m.key] == nil else { continue }
            if let kept = talk.transcript(roomId: roomId, key: m.key) {
                words[m.key] = kept
            } else if m.seq > 0 || m.own {
                waiting.append(m)
            }
        }
        guard transcribesByItself, recognizer?.available == true, !waiting.isEmpty, autoRun == nil else { return }
        autoRun = Task { [weak self] in
            for m in waiting.reversed() {
                guard let self, !Task.isCancelled else { return }
                if self.words[m.key] == nil { await self.transcribe(m) }
            }
            self?.autoRun = nil
        }
    }

    @ObservationIgnored private var autoRun: Task<Void, Never>?

    /// Gives the voice notes' lines their words and state as they are now
    /// (MessageItem.transcript); a line that gains words is a changed
    /// item, so the column measures it again.
    private func showWords() {
        items = items.map { item in
            guard case .message(let m) = item, case .voice = m.message.body else { return item }
            let shown = m.with(transcript: words[m.message.key], transcribing: transcribing.contains(m.message.key))
            return shown == m ? item : .message(shown)
        }
    }

    /// A swipe on a bubble, or Reply in its menu.
    public func reply(to message: ChatMessage) {
        if editing != nil { endEdit() }
        replyingTo = message
    }

    public func cancelReply() {
        replyingTo = nil
    }

    // MARK: A bubble's menu

    /// The reactions offered first in the long press's row.
    public static let quickReactions = ["❤️", "👍", "😂", "😮", "😢", "🙏"]

    /// Adds one's reaction, or takes it back.
    public func react(_ message: ChatMessage, _ emoji: String) {
        attempt { try talk.react(roomId: roomId, key: message.key, emoji: emoji) }
    }

    public func delete(_ message: ChatMessage, forEveryone: Bool) {
        attempt { try talk.delete(roomId: roomId, key: message.key, forEveryone: forEveryone) }
    }

    public func retry(_ message: ChatMessage) {
        attempt { try talk.retry(roomId: roomId, key: message.key) }
    }

    public func discard(_ message: ChatMessage) {
        attempt { try talk.discard(roomId: roomId, key: message.key) }
    }

    /// Sends a copy of the message to other chats.
    public func forward(_ message: ChatMessage, to rooms: [Int64]) async {
        do {
            try await talk.forward(roomId: roomId, key: message.key, to: rooms)
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    public func errorSeen() {
        error = nil
    }

    // MARK: Grouping

    /// The messages as the column draws them: a day's name before each
    /// day's first, each message with its place in its run. `group`: the
    /// chat is a group (names and pictures stand by the runs). `blocks`
    /// reads a message's words (a model passes its cache); `words` and
    /// `transcribing` are the voice notes' words recognised on this
    /// device, by key.
    static func items(_ messages: [ChatMessage], time: ChatTime, now: Date, group: Bool,
                      blocks: (ChatMessage) -> [MessageBlock] = { $0.body.words.map(MessageText.blocks) ?? [] },
                      words: [String: String] = [:], transcribing: Set<String> = []) -> [ChatItem] {
        var out: [ChatItem] = []
        out.reserveCapacity(messages.count + 4)
        for (i, m) in messages.enumerated() {
            let prev = i > 0 ? messages[i - 1] : nil
            let next = i + 1 < messages.count ? messages[i + 1] : nil
            let newDay = prev.map { !time.sameDay($0.sentAtMs, m.sentAtMs) } ?? true
            if newDay { out.append(.day(time.dayLabel(m.sentAtMs, now: now), at: m.sentAtMs)) }
            out.append(.message(MessageItem(message: m, startsRun: newDay || !sameRun(prev, m, time),
                                            endsRun: !sameRun(m, next, time), time: time.time(m.sentAtMs),
                                            blocks: blocks(m), inGroup: group,
                                            transcript: words[m.key], transcribing: transcribing.contains(m.key))))
        }
        return out
    }

    /// Two neighbours belong to one run: one sender, one day, close in time,
    /// and neither a notice nor a call's line (each stands alone, with the
    /// gap between runs around it: a call is an event, not part of what
    /// was said). The server writes as many (bots, the Copilot) under one
    /// sender id, so the name must match too.
    private static func sameRun(_ a: ChatMessage?, _ b: ChatMessage?, _ time: ChatTime) -> Bool {
        guard let a, let b, !standsAlone(a), !standsAlone(b) else { return false }
        return a.senderId == b.senderId && a.senderName == b.senderName && time.sameDay(a.sentAtMs, b.sentAtMs) && b.sentAtMs - a.sentAtMs <= runGapMs
    }

    /// A notice or a call's line: never part of a run.
    private static func standsAlone(_ m: ChatMessage) -> Bool {
        switch m.body {
        case .notice, .call: true
        default: false
        }
    }

    private var messageCount: Int {
        items.reduce(0) { if case .message = $1 { $0 + 1 } else { $0 } }
    }

    private func attempt(_ work: () throws -> Void) {
        do {
            try work()
            reload()
        } catch {
            self.error = CoreErrors.message(error)
        }
    }
}
