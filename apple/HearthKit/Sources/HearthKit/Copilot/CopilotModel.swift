// The Copilot's state for the session (plan section 7): the chats (from
// the device at once, Hearth's list behind), the chat open with its turns,
// the turn being written as it streams, what the next question carries
// (the model, files attached) and the person's Show steps.
//
// A turn streams through the core (CopilotRun.next): each call hands over
// everything that arrived since the last, so the turn is drawn once per
// update and never falls behind a fast model. When it ends, the chat as
// Hearth keeps it replaces the streamed turn.
//
// While a chat is open, turns made on the person's other devices are
// heard of on Hearth's live event stream (CopilotWatch) and the chat is
// read again, so the next question is asked after them.

import Foundation
import HearthCore
import Observation

@MainActor
@Observable
public final class CopilotModel {
    /// How many chats the list reads from the device.
    public static let listed: UInt32 = 200

    /// Before the device has the settings: off, Summary, no models.
    public static let noPrefs = CopilotPrefs(available: false, steps: .summary, mine: "", models: [])

    /// The chats, pinned first, then newest.
    public private(set) var chats: [CopilotChat] = []
    /// The person's settings and the models offered.
    public private(set) var prefs: CopilotPrefs
    /// The chat open: its id (0: a new chat, not sent yet), nil: none.
    public private(set) var chat: Int64?
    /// Its title.
    public private(set) var title = ""
    /// Its turns, oldest first; the one being written is the last.
    public private(set) var turns: [CopilotTurn] = []
    /// Older turns are on Hearth.
    public private(set) var more = false
    /// An answer is being written from this device.
    public private(set) var writing = false
    /// The model the next question goes to (empty: the person's).
    public var model = ""
    /// Files attached to the next question.
    public private(set) var attached: [CopilotAttachment] = []
    /// The turn whose Summary is open (its key), or nil.
    public var summary: Int64?
    /// Hearth could not be reached at the last refresh.
    public private(set) var offline = false
    /// A refusal or failure in Hearth's words, shown once.
    public private(set) var notice: String?
    /// The words of a question Hearth refused, given back to the field.
    public var returned: String?

    @ObservationIgnored public let core: any CopilotProtocol
    @ObservationIgnored let budgets: Budgets?
    /// Told when an update has been taken (the view's frame ends its span).
    @ObservationIgnored public var onTaken: () -> Void = {}
    /// The turn being followed; another start or chat ends it.
    @ObservationIgnored private var following: Task<Void, Never>?
    @ObservationIgnored private var followed = 0
    /// The watch for turns made elsewhere, while a chat is open.
    @ObservationIgnored private var watching: Task<Void, Never>?

    public init(core: any CopilotProtocol, budgets: Budgets? = nil) {
        self.core = core
        self.budgets = budgets
        prefs = (try? core.prefs()) ?? Self.noPrefs
        reload()
    }

    /// The model answering when none is chosen.
    public var effectiveModel: String { model.isEmpty ? prefs.mine : model }

    /// Reads the chats from the device.
    public func reload() {
        let began = ContinuousClock.now
        chats = (try? core.chats(limit: Self.listed, offset: 0)) ?? chats
        budgets?.copilotListed(chats: chats.count, in: ContinuousClock.now - began)
    }

    /// Hearth's chats and settings brought to the device.
    public func refresh() async {
        do {
            if try await core.refreshChats() { reload() }
            prefs = try await core.refreshPrefs()
            offline = false
        } catch CoreError.Offline {
            offline = true
        } catch {
            say(error)
        }
    }

    /// Opens chat `id`: its turns from the device at once, Hearth's behind.
    public func open(_ id: Int64) async {
        guard chat != id else { return }
        stopFollowing()
        watch()
        chat = id
        summary = nil
        attached = []
        let kept = try? core.thread(id: id)
        title = kept?.title ?? chats.first { $0.id == id }?.title ?? ""
        show(kept)
        do {
            let fresh = try await core.refreshThread(id: id)
            if chat == id, !writing { show(fresh) }
        } catch CoreError.Offline {
            offline = true
        } catch {
            say(error)
        }
    }

    /// A new chat, empty until its first question.
    public func newChat() {
        stopFollowing()
        chat = 0
        title = ""
        turns = []
        more = false
        summary = nil
        attached = []
    }

    /// Back to the list (phones).
    public func close() {
        chat = nil
        summary = nil
        watching?.cancel()
        watching = nil
    }

    /// Follows the live event stream while a chat is open: a turn made on
    /// another device in the chat shown (or events missed while the stream
    /// was down: 0) reads the chat again, unless this device is writing.
    private func watch() {
        guard watching == nil else { return }
        let w = core.watch()
        watching = Task { [weak self, core] in
            while !Task.isCancelled {
                do {
                    let changed = try await w.changed()
                    guard let self else { return }
                    guard let id = self.chat, id != 0, changed == 0 || changed == id, !self.writing else { continue }
                    let fresh = try await core.refreshThread(id: id)
                    if self.chat == id, !self.writing { self.show(fresh) }
                } catch {
                    try? await Task.sleep(for: .seconds(5))
                }
            }
        }
    }

    private func show(_ t: CopilotThread?) {
        turns = t?.turns ?? []
        more = t?.more ?? false
        if let t, !t.title.isEmpty { title = t.title }
    }

    /// The turns above the first one shown.
    public func older() async {
        guard let id = chat, more, id != 0 else { return }
        do { show(try await core.older(id: id)) } catch { say(error) }
    }

    /// Sends `text` in the chat open (a new chat when none is). The words
    /// come back to the field (`returned`) when Hearth refuses them.
    public func send(_ text: String) {
        let q = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty, !writing else { return }
        if chat == nil { newChat() }
        watch()
        let id = chat ?? 0
        let files = attached
        attached = []
        let model = self.model
        start { [core] in
            try await core.send(chat: id, text: q, model: model, attachments: files.map(\.id))
        } refused: { [weak self] in
            self?.attached = files
            self?.returned = q
        }
    }

    /// Answers turn `key`'s question again.
    public func again(_ key: Int64) {
        guard let id = chat else { return }
        let model = self.model
        start { [core] in try await core.again(chat: id, key: key, model: model) }
    }

    /// Goes on with turn `key`'s answer that ended before it finished.
    public func goOn(_ key: Int64) {
        guard let id = chat else { return }
        start { [core] in try await core.goOn(chat: id, key: key) }
    }

    /// Confirms or declines a proposal of turn `key`.
    public func decide(_ key: Int64, action: Int64, yes: Bool) {
        guard let id = chat else { return }
        start { [core] in try await core.decide(chat: id, key: key, action: action, yes: yes) }
    }

    /// Stops the answer being written; Hearth keeps what was written.
    public func stop() async {
        guard let id = chat, id != 0 else { return }
        do { try await core.stop(id: id) } catch { say(error) }
    }

    /// Starts a turn and follows it to its end.
    private func start(_ open: @escaping @Sendable () async throws -> CopilotRun, refused: @escaping @MainActor () -> Void = {}) {
        guard !writing else { return }
        writing = true
        followed += 1
        let me = followed
        following = Task { [weak self] in
            let run: CopilotRun
            do {
                run = try await open()
            } catch {
                guard let self else { return }
                self.writing = false
                refused()
                self.say(error)
                return
            }
            while let u = await run.next() {
                // A chat opened meanwhile: this one goes on in the core
                // (and is kept there), but no longer here.
                guard let self, self.followed == me else { return }
                self.take(u)
            }
            if let self, self.followed == me { self.writing = false }
        }
    }

    private func stopFollowing() {
        followed += 1
        following = nil
        writing = false
    }

    /// One update of the turn being written.
    func take(_ u: CopilotUpdate) {
        let began = ContinuousClock.now
        if chat == 0, u.chat != 0 {
            chat = u.chat
            reload()
        }
        if !u.title.isEmpty { title = u.title }
        if u.finished, let settled = u.thread {
            show(settled)
            reload()
        } else {
            turns = Array(turns.prefix(Int(u.cut))) + [u.turn]
        }
        if u.finished { writing = false }
        budgets?.copilotUpdated(in: ContinuousClock.now - began)
        onTaken()
    }

    /// Attaches a file of Files (its id) to the next question.
    public func attach(_ file: Int64) async {
        do { attached.append(try await core.attach(file: file)) } catch { say(error) }
    }

    /// Takes an attachment off.
    public func unattach(_ a: CopilotAttachment) async {
        attached.removeAll { $0.id == a.id }
        do { try await core.unattach(id: a.id) } catch { say(error) }
    }

    /// Deletes chat `id`.
    public func delete(_ id: Int64) async {
        chats.removeAll { $0.id == id }
        if chat == id { close() }
        do { try await core.delete(id: id) } catch {
            say(error)
            reload()
        }
    }

    /// Settings' Show steps.
    public func setSteps(_ s: CopilotSteps) async {
        prefs.steps = s
        do { prefs = try await core.setSteps(steps: s) } catch { say(error) }
    }

    /// A page's HTML (the result card's page), fetched with the session.
    public func page(_ key: String) async -> String? {
        do { return try await core.page(key: key) } catch {
            say(error)
            return nil
        }
    }

    /// A picture's file on the device.
    public func picture(_ key: String, dark: Bool) async -> String? {
        try? await core.picture(key: key, dark: dark)
    }

    /// A presentation's, report's or infographic's state.
    public func made(_ kind: String, _ key: String) async -> CopilotMade? {
        try? await core.made(kind: kind, key: key)
    }

    /// The notice was shown.
    public func noticeSeen() { notice = nil }

    private func say(_ error: any Error) {
        if case .Offline? = error as? CoreError {
            offline = true
            return
        }
        notice = CoreErrors.message(error)
    }
}
