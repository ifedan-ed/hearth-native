// Hearth Talk's top state: the session it shares with Hearth, the signed-in
// account's Talk, and what Talk reports (the list's changes, a chat's,
// someone typing, a call coming in).

import Foundation
import HearthCore
import HearthKit
import Observation
import ShareKit

@MainActor
@Observable
public final class TalkAppModel {
    /// Sign-in and sign-out, shared with Hearth (one session for both).
    public let session: SessionModel
    /// The signed-in account's Talk; nil while signed out.
    public private(set) var talk: (any TalkService)?
    /// The chat list; nil while signed out.
    public private(set) var list: ChatListModel?
    /// Whether this device can read Talk's messages yet.
    public private(set) var keyState: KeyState = .ready
    /// The open chat, kept so the live stream reaches it.
    public private(set) var chat: ChatModel?
    /// A chat asked to open from outside the screens (a notification's
    /// tap): the screens open it and set this back to nil.
    public var askedChat: Int64?
    /// New chat asked for from outside the screens (the Home Screen's
    /// menu), kept through a sign-in: the screens open it and set this
    /// back to false.
    public var asksNewChat = false
    /// A call someone started, until answered or declined.
    public private(set) var incoming: IncomingCall?
    /// The call one is in.
    public private(set) var call: CallModel?
    /// Direct calls this person hung up here: over for both, though the
    /// list says so a moment later. A group's goes on without them.
    public private(set) var hungUp: Set<Int64> = []
    /// Unread messages in chats not muted: the app's badge.
    public private(set) var unread: UInt32 = 0
    public private(set) var notice: String?
    /// How many times Talk's live stream opened: one more, and the
    /// connection is back (pictures that could not be fetched are asked
    /// for again at once).
    public private(set) var streams = 0
    /// What other apps shared, waiting for its chat (Send to).
    public let shares: SharesModel

    /// Makes Talk for the signed-in account (CoreTalk over the core, or the
    /// sample chats in a test build) with the stream its reports go to.
    public typealias MakeTalk = @MainActor (Account) throws -> (any TalkService, TalkEvents)

    @ObservationIgnored private let makeTalk: MakeTalk
    @ObservationIgnored private let coreEvents: AsyncStream<CoreEvent>
    @ObservationIgnored private var listening: Task<Void, Never>?
    /// The app is in the foreground: Talk's live stream runs (also for an
    /// account that signs in meanwhile).
    @ObservationIgnored private var inFront = false
    /// Told of a call coming in (the system's call screen, CallKit).
    @ObservationIgnored public var onIncoming: @MainActor (IncomingCall) -> Void = { _ in }
    /// Told when the unread count changes (the app's badge).
    @ObservationIgnored public var onUnread: @MainActor (UInt32) -> Void = { _ in }
    /// The chats with the newest messages (the Home Screen's menu).
    @ObservationIgnored public private(set) var newestChats: [TalkHomeMenu.Entry] = []
    /// Told when those change; none once signed out.
    @ObservationIgnored public var onNewestChats: @MainActor ([TalkHomeMenu.Entry]) -> Void = { _ in }
    /// Told when a call stops ringing here: answered or declined
    /// elsewhere, over (the push's word or the live stream's), or rung
    /// for ``ringFor`` unanswered.
    @ObservationIgnored public var onRingEnded: @MainActor (_ callId: Int64, _ why: CallEnd) -> Void = { _, _ in }
    /// Told as a call moves on (joined, live, over), whether or not its
    /// screen draws: it draws nothing while the phone is locked.
    @ObservationIgnored public var onCallPhase: @MainActor (CallModel, CallModel.Phase) -> Void = { _, _ in }
    /// How long a call rings here before it stops by itself, as the web's
    /// ring: a lost "stop" never leaves a phone ringing.
    @ObservationIgnored public var ringFor: Duration = .seconds(45)
    @ObservationIgnored private var ringTimer: Task<Void, Never>?
    /// The device's VoIP token and APNs environment, once the system gave
    /// them: registered with Hearth now and after every sign-in.
    @ObservationIgnored private var pushToken: (token: String, environment: String)?
    /// The device's alert token for notifications of new messages, the same way.
    @ObservationIgnored private var chatToken: (token: String, environment: String)?
    /// Told when the session ends (`wiped`: Hearth wiped this device): the
    /// platform deletes what it holds.
    @ObservationIgnored public var onSignedOut: @MainActor (_ wiped: Bool) -> Void = { _ in }

    public init(core: any HearthProtocol, coreEvents: AsyncStream<CoreEvent>,
                shares: SharesModel = SharesModel(box: nil) { _ in .init(mime: "") }, makeTalk: @escaping MakeTalk) {
        session = SessionModel(core: core)
        self.shares = shares
        self.coreEvents = coreEvents
        self.makeTalk = makeTalk
        session.onSignedIn = { [weak self] account, changed in if changed { self?.signedIn(account) } }
        session.onSignedOut = { [weak self] wiped in self?.signedOut(wiped: wiped) }
        if let account = session.account { signedIn(account) }
    }

    /// For the app's life: checks the kept session with Hearth and passes
    /// on what the core reports.
    public func run() async {
        await withDiscardingTaskGroup { group in
            group.addTask { await self.session.restore() }
            group.addTask { await self.listenCore() }
        }
    }

    /// The app came to the front: Talk's live stream starts, and the
    /// account is read again (a session Hearth's sign-out ended answers
    /// 401, and sign-in shows).
    public func cameToFront() async {
        inFront = true
        shares.look()
        talk?.start()
        await session.refreshAccount()
        list?.reload()
    }

    /// The app went behind: the live stream stops (push takes over).
    public func wentBehind() {
        inFront = false
        talk?.stop()
    }

    /// The words written in each chat and not sent, for when it is opened
    /// again. In memory: they are to be sealed, and never lie on the
    /// device unsealed.
    @ObservationIgnored private var drafts: [Int64: String] = [:]

    /// The chat a link of Hearth's names ("hearthtalk:///talk/r/42", or
    /// the same path on the server): the Hearth app hands these to Talk,
    /// as from its "Call from" notification.
    public static func chat(in url: URL) -> Int64? {
        let parts = url.path.split(separator: "/")
        guard parts.count >= 3, parts[0] == "talk", parts[1] == "r", let id = Int64(parts[2]), id > 0 else { return nil }
        return id
    }

    /// A full-screen call or viewer can hide and then reveal the same
    /// chat. Reattach its draft and live updates only on this account.
    public func open(chat roomId: Int64, resuming previous: ChatModel? = nil) -> ChatModel? {
        guard let talk else { return nil }
        if let chat, chat.roomId == roomId { return chat }
        chat?.showing(nil)
        let model: ChatModel
        if let previous, previous.roomId == roomId, previous.talk === talk {
            model = previous
        } else {
            model = ChatModel(talk: talk, roomId: roomId)
        }
        model.recognizer = recognizer
        model.transcribesByItself = transcribesVoiceNotes
        model.makesPreviews = makesLinkPreviews
        if model.draft.isEmpty, let kept = drafts[roomId] { model.draft = kept }
        if let words = sharedWords.removeValue(forKey: roomId) { model.shared(words) }
        chat = model
        return model
    }

    // MARK: Shared from another app

    /// Words shared to a chat that was not open: for its field, once it is.
    @ObservationIgnored private var sharedWords: [Int64: String] = [:]

    /// Sends the share waiting to the chat chosen for it, which opens: its
    /// words into the field, for the person to send; its files as attached
    /// ones go, in order, each copy removed once Talk has sealed it. One
    /// that cannot be read, or is larger than a chat takes, is said, and the
    /// others go; refused with Talk behind (a locked device lets nobody read
    /// them), it and the rest wait in the box again. The files are sealed off
    /// the main thread: a share may hold many.
    public func sendShared(to roomId: Int64) async {
        guard let talk, let share = shares.take() else { return }
        if let chat, chat.roomId == roomId {
            chat.shared(share.text)
        } else {
            sharedWords[roomId] = [sharedWords[roomId] ?? "", share.text].filter { !$0.isEmpty }.joined(separator: "\n")
        }
        askedChat = roomId
        let measure = shares.measure
        for file in share.files {
            do {
                try await Task.detached {
                    let m = measure(file.url)
                    _ = try talk.sendFile(roomId: roomId, path: file.url.path, mime: m.mime, name: file.name,
                                          width: m.width, height: m.height, caption: "", replyTo: nil)
                }.value
            } catch {
                guard inFront else { return shares.putBack(share) }
                notice = CoreErrors.message(error)
            }
            shares.box?.remove(file)
            if let chat, chat.roomId == roomId { chat.reload() }
        }
        shares.finished(share)
    }

    // MARK: Voice notes' words

    /// The device's own speech recognition (the app's; nil in tests that
    /// leave it out). Transcribe and its setting show only where it is
    /// available.
    @ObservationIgnored public var recognizer: (any VoiceRecognizer)?
    /// Where the setting is kept (the app's own defaults).
    @ObservationIgnored public var settings: UserDefaults = .standard
    static let transcribeKey = "talk.transcribeVoiceNotes"

    /// Voice notes are transcribed on this device as they show (the
    /// person's setting; off until they turn it on).
    public var transcribesVoiceNotes: Bool {
        get {
            access(keyPath: \.transcribesVoiceNotes)
            return settings.bool(forKey: Self.transcribeKey)
        }
        set {
            withMutation(keyPath: \.transcribesVoiceNotes) { settings.set(newValue, forKey: Self.transcribeKey) }
            chat?.transcribesByItself = newValue
        }
    }

    static let previewsKey = "talk.linkPreviews"

    /// Links in one's messages get a preview made by this device (the
    /// person's setting; on until they turn it off).
    public var makesLinkPreviews: Bool {
        get {
            access(keyPath: \.makesLinkPreviews)
            return settings.object(forKey: Self.previewsKey) as? Bool ?? true
        }
        set {
            withMutation(keyPath: \.makesLinkPreviews) { settings.set(newValue, forKey: Self.previewsKey) }
            chat?.makesPreviews = newValue
        }
    }

    /// Whether this device recognises speech on the device itself.
    public var canTranscribe: Bool { recognizer?.available == true }

    /// A thread of a chat, opened over it.
    public func thread(roomId: Int64, rootKey: String) -> ThreadModel? {
        guard let talk else { return nil }
        return ThreadModel(talk: talk, roomId: roomId, rootKey: rootKey)
    }

    /// The open chat was closed.
    public func closed(chat model: ChatModel) {
        // Words being changed in a sent message are no draft.
        let draft = model.editing == nil ? model.draft : ""
        drafts[model.roomId] = draft.isEmpty ? nil : draft
        if chat === model {
            model.showing(nil)
            chat = nil
        }
    }

    // MARK: Calls

    /// Starts a call in a chat with LiveKit's `media`.
    public func startCall(roomId: Int64, title: String, video: Bool, media: any CallMedia) async {
        await starting(roomId: roomId, title: title, video: video, media: media)?.start()
    }

    /// The call about to be started, on the screen at once; nil while
    /// another is on or rings.
    public func starting(roomId: Int64, title: String, video: Bool, media: any CallMedia) -> CallModel? {
        clearEnded()
        guard let talk, call == nil, incoming == nil else { return nil }
        let model = CallModel(talk: talk, media: media, roomId: roomId, title: title, video: video)
        model.ringFor = ringFor
        model.endsUnanswered = (try? talk.room(id: roomId))?.kind == .direct
        model.direct = model.endsUnanswered
        show(model)
        return model
    }

    private func show(_ model: CallModel) {
        model.onPhase = { [weak self, weak model] phase in
            guard let self, let model else { return }
            if phase == .ended, model.direct, model.endedHere, let id = model.callId { self.hungUp.insert(id) }
            self.onCallPhase(model, phase)
        }
        call = model
    }

    /// A call that is over keeps its screen a moment to say so. It makes
    /// way at once for the next one.
    private func clearEnded() {
        if call?.phase == .ended { call = nil }
    }

    /// Answers the call coming in.
    public func answer(media: any CallMedia) async {
        guard let callId = incoming?.callId else { return }
        await answering(media: media)?.answer(callId: callId)
    }

    /// Takes the invitation: from here no word that it stopped ringing
    /// (this answer's own comes back too) can stop the call.
    public func answering(media: any CallMedia) -> CallModel? {
        clearEnded()
        guard let talk, let invite = incoming, call == nil else { return nil }
        incoming = nil
        ringTimer?.cancel()
        let title = (try? talk.room(id: invite.roomId))?.name ?? invite.callerName
        let model = CallModel(talk: talk, media: media, roomId: invite.roomId, title: title, video: invite.video)
        model.direct = (try? talk.room(id: invite.roomId))?.kind == .direct
        show(model)
        return model
    }

    public func decline() async {
        guard let talk, let invite = incoming else { return }
        incoming = nil
        ringTimer?.cancel()
        try? await talk.declineCall(roomId: invite.roomId, callId: invite.callId)
    }

    /// `model`'s screen closed after the call ended (not one begun since).
    public func callClosed(_ model: CallModel) {
        if call === model { call = nil }
    }

    // MARK: Push

    /// The system handed out a VoIP token: kept, and registered with Hearth
    /// while signed in.
    public func received(pushToken token: String, environment: String) async {
        pushToken = (token, environment)
        await registerPush()
    }

    /// The system handed out an alert token (notifications of new
    /// messages): kept, and registered with Hearth while signed in.
    public func received(chatToken token: String, environment: String) async {
        chatToken = (token, environment)
        await registerChatPush()
    }

    /// A call push arrived (PushKit): Ring rings (as Talk's own
    /// call_incoming does); Answered and End stop the ringing.
    public func pushed(_ call: PushedCall) {
        switch call.state {
        case .ring:
            guard incoming?.callId != call.callId else { return }
            let invite = IncomingCall(callId: call.callId, roomId: call.roomId, callerId: 0, callerName: call.callerName,
                                      video: call.video)
            ring(invite)
        case .answered, .end:
            ringStopped(call.callId, call.state == .answered ? .elsewhere : .unanswered)
        }
    }

    /// Whose call the phone shows (its call screen and the Phone app's
    /// Recents): a group by the chat's name, else the caller; the chat's
    /// name also where the push named nobody. Empty when neither is known.
    func callName(roomId: Int64, caller: String) -> String {
        let room = try? talk?.room(id: roomId)
        if let room, room.kind != .direct || caller.isEmpty, !room.name.isEmpty { return room.name }
        return caller
    }

    /// A call rings here (the live stream or a push): the system's call
    /// screen, and its own end after ``ringFor``.
    private func ring(_ invite: IncomingCall) {
        // CallKit offers one call. A second ring must never change which
        // person that answer button connects to or extend the first ring.
        clearEnded()
        guard call == nil, incoming == nil else { return }
        incoming = invite
        onIncoming(invite)
        ringTimer?.cancel()
        ringTimer = Task { [weak self, ringFor] in
            try? await Task.sleep(for: ringFor)
            guard !Task.isCancelled, let self, self.incoming?.callId == invite.callId else { return }
            self.ringStopped(invite.callId, .unanswered)
        }
    }

    /// `callId` stops ringing here (the system's call screen is told).
    public func ringStopped(_ callId: Int64, _ why: CallEnd = .elsewhere) {
        if incoming?.callId == callId {
            incoming = nil
            ringTimer?.cancel()
        }
        onRingEnded(callId, why)
    }

    private func registerPush() async {
        guard let talk, let pushToken else { return }
        do {
            try await talk.registerPush(token: pushToken.token, apnsEnvironment: pushToken.environment)
        } catch {
            notice = CoreErrors.message(error)
        }
    }

    private func registerChatPush() async {
        guard let talk, let chatToken else { return }
        do {
            try await talk.registerChatPush(token: chatToken.token, apnsEnvironment: chatToken.environment)
        } catch {
            notice = CoreErrors.message(error)
        }
    }

    // MARK: Keys

    /// Opens Talk: unlocks with what is kept or Hearth's sealed copy.
    public func openTalk() async {
        guard let talk else { return }
        do {
            keyState = try await talk.open()
        } catch {
            notice = CoreErrors.message(error)
        }
        list?.reload()
    }

    /// Unlocks with the passkey's answer (``KeyState/needsPasskey``).
    public func unlock(credentialId: String, prfOutput: [UInt8]) async {
        guard let talk else { return }
        do {
            keyState = try await talk.unlockWithPasskey(credentialId: credentialId, prfOutput: prfOutput)
        } catch {
            notice = CoreErrors.message(error)
        }
        list?.reload()
    }

    /// Something the app tried failed: shown once, in the core's words.
    public func failed(_ error: any Error) {
        notice = CoreErrors.message(error)
    }

    public func noticeSeen() {
        notice = nil
    }

    // MARK: Internals

    /// The core's session events (signed out, wiped).
    private func listenCore() async {
        for await event in coreEvents { session.handle(event) }
    }

    private func signedIn(_ account: Account) {
        do {
            let (talk, events) = try makeTalk(account)
            self.talk = talk
            keyState = talk.keyState()
            list = ChatListModel(talk: talk)
            if inFront { talk.start() }
            // A new sign-in: the device's VoIP and alert tokens (when the
            // system gave them already) for this session.
            if pushToken != nil { Task { await registerPush() } }
            if chatToken != nil { Task { await registerChatPush() } }
            // Said even when it is none: the icon may show an old number.
            unread = talk.unreadTotal()
            onUnread(unread)
            updateNewest()
            listening?.cancel()
            listening = Task { [weak self] in
                for await event in events.stream { self?.handle(event) }
            }
        } catch {
            notice = CoreErrors.message(error)
        }
    }

    private func signedOut(wiped: Bool) {
        listening?.cancel()
        listening = nil
        talk?.stop()
        talk = nil
        list = nil
        chat = nil
        drafts = [:]
        sharedWords = [:]
        // A share waits through a sign-in: it is nobody's yet.
        if wiped { shares.wipe() }
        if let incoming { ringStopped(incoming.callId) }
        // The microphone and the system's call go with the session.
        if let call { Task { await call.hangUp() } }
        call = nil
        unread = 0
        onUnread(0)
        asksNewChat = false
        newestChats = []
        onNewestChats([])
        onSignedOut(wiped)
    }

    private func handle(_ event: TalkEvent) {
        switch event {
        case .streamResumed:
            streams += 1
            if let chat { Task { await chat.resumed() } }
        case .roomsChanged:
            list?.reload()
            updateNewest()
            updateUnread()
        case .roomChanged(let id):
            if chat?.roomId == id { chat?.reload() }
            list?.reload()
            updateNewest()
            updateUnread()
        case .typing(let id, let names):
            if chat?.roomId == id { chat?.typing(names) }
            list?.reload()
        case .callIncoming(let invite):
            ring(invite)
        case .callChanged(let roomId, let callId, let active):
            // The Calls tab and an open chat's Join follow.
            list?.reload()
            if chat?.roomId == roomId { chat?.reload() }
            if !active, incoming?.callId == callId { ringStopped(callId, .unanswered) }
            Task { await call?.callChanged(callId: callId, active: active) }
        case .ringStopped(let roomId, let callId):
            // The live stream's word beside the push's: answered or
            // declined on another device, or over.
            let live = (try? talk?.room(id: roomId))?.call?.active == true
            ringStopped(callId, live ? .elsewhere : .unanswered)
        case .callKey(let callId, let key, let index):
            call?.keyChanged(callId: callId, key: key, index: index)
        case .keyState(let state):
            keyState = state
            list?.reload()
        }
    }

    /// The Home Screen's menu follows the list just read; not while a
    /// search leaves only its matches there (the next change does).
    private func updateNewest() {
        guard let list, list.query.isEmpty else { return }
        let newest = TalkHomeMenu.newest((list.pinned + list.rows).map(\.chat))
        guard newest != newestChats else { return }
        newestChats = newest
        onNewestChats(newest)
    }

    private func updateUnread() {
        let total = talk?.unreadTotal() ?? 0
        guard total != unread else { return }
        unread = total
        onUnread(total)
    }
}
