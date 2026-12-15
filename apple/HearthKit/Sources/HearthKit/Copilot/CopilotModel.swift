// The Copilot's state for the session (plan section 7): the chats (from
// the device at once, Hearth's list behind) with their folders, the chat
// open with its turns, the turn being written as it streams, what the
// next question carries (the model, pictures, files attached, where it
// goes: the end, after an earlier answer, a new version of a question)
// and the person's Show steps. The history (CopilotModel+History), what
// the Copilot made and saving (CopilotModel+Results) and read aloud
// (CopilotAloud) are in their own files.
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
    public static let noPrefs = CopilotPrefs(
        available: false, steps: .summary, mine: "", models: [], images: false, pictures: false)

    /// The chats, pinned first, then newest (a chat being deleted, while
    /// it can be undone, left out).
    public internal(set) var chats: [CopilotChat] = []
    /// The chat folders, in Hearth's order.
    public internal(set) var folders: [CopilotFolder] = []
    /// The person's settings and the models offered.
    public internal(set) var prefs: CopilotPrefs
    /// The chat open: its id (0: a new chat, not sent yet), nil: none.
    public internal(set) var chat: Int64?
    /// Its title.
    public internal(set) var title = ""
    /// Its turns, oldest first; the one being written is the last.
    public internal(set) var turns: [CopilotTurn] = []
    /// Older turns are on Hearth.
    public internal(set) var more = false
    /// An answer is being written from this device.
    public internal(set) var writing = false
    /// The model the next question goes to (empty: the person's).
    public var model = ""
    /// Whether the image model may make pictures for the next question
    /// (nil: the person's setting).
    public var pictures: Bool?
    /// Files attached to the next question.
    public internal(set) var attached: [CopilotAttachment] = []
    /// Files being uploaded to attach, by name.
    public internal(set) var uploading: [String] = []
    /// Branch from here: the turn (its key) whose answer the next
    /// question follows; nil: the chat's end.
    public internal(set) var branching: Int64?
    /// A question written while an answer is being written, sent when it
    /// ends (the web's queue); the cross takes it back.
    public internal(set) var queued: String?
    /// A new chat's folder (0: none), for New chat in a folder's menu.
    public internal(set) var folder: Int64 = 0
    /// The turn whose Summary is open (its key), or nil.
    public var summary: Int64?
    /// The turn whose question is being edited in place (its key), or nil.
    public var editing: Int64?
    /// Hearth could not be reached at the last refresh.
    public internal(set) var offline = false
    /// A refusal or failure in Hearth's words, shown once.
    public internal(set) var notice: String?
    /// What was just done, shown for a moment (Saved, Deleted), with its
    /// action (Show, Undo).
    public internal(set) var banner: CopilotBanner?
    /// The words of a question Hearth refused, given back to the field.
    public var returned: String?

    @ObservationIgnored public let core: any CopilotProtocol
    @ObservationIgnored let budgets: Budgets?
    /// The updates of a turn taken so far: a view that does not follow the
    /// end learns from it that words came below, which the end's own
    /// layout does not say when it is out of view (a lazy list lays out
    /// only what is near the screen).
    public private(set) var updates = 0
    /// Told when an update has been taken (the view's frame ends its span).
    @ObservationIgnored public var onTaken: () -> Void = {}
    /// The turn being followed; another start or chat ends it.
    @ObservationIgnored private var following: Task<Void, Never>?
    @ObservationIgnored private var followed = 0
    /// The watch for turns made elsewhere, while a chat is open.
    @ObservationIgnored private var watching: Task<Void, Never>?
    /// Chats deleted while Undo is offered: their deletion's task.
    @ObservationIgnored var deleting: [Int64: Task<Void, Never>] = [:]
    /// The banner's own clock: a newer banner replaces it.
    @ObservationIgnored var bannerShown = 0

    public init(core: any CopilotProtocol, budgets: Budgets? = nil) {
        self.core = core
        self.budgets = budgets
        prefs = (try? core.prefs()) ?? Self.noPrefs
        folders = (try? core.folders()) ?? []
        reload()
    }

    /// The model answering when none is chosen.
    public var effectiveModel: String { model.isEmpty ? prefs.mine : model }

    /// A picture is attached and the chosen model cannot see pictures (the
    /// composer says so, and does not send).
    public var blind: Bool {
        attached.contains { $0.kind == "picture" } && !(prefs.models.first { $0.name == effectiveModel }?.vision ?? true)
    }

    /// Reads the chats from the device.
    public func reload() {
        let began = ContinuousClock.now
        let kept = (try? core.chats(limit: Self.listed, offset: 0)) ?? chats
        chats = kept.filter { deleting[$0.id] == nil }
        budgets?.copilotListed(chats: chats.count, in: ContinuousClock.now - began)
    }

    /// Hearth's chats, folders and settings brought to the device.
    public func refresh() async {
        do {
            if try await core.refreshChats() { reload() }
            prefs = try await core.refreshPrefs()
            folders = try await core.refreshFolders()
            offline = false
            settled()
        } catch CoreError.Offline {
            offline = true
        } catch {
            say(error)
        }
    }

    /// Opens chat `id`: its turns from the device at once, Hearth's behind.
    /// The chat already open is left as it is, unless it shows nothing (its
    /// read failed: Hearth restarting, offline): then it is read again, so
    /// a tap on it is never a dead end.
    public func open(_ id: Int64) async {
        if chat == id, !turns.isEmpty || writing { return }
        stopFollowing()
        watch()
        chat = id
        resetComposer()
        let kept = try? core.thread(id: id)
        title = kept?.title ?? chats.first { $0.id == id }?.title ?? ""
        show(kept)
        do {
            let fresh = try await core.refreshThread(id: id)
            if chat == id, !writing { show(fresh) }
            settled()
        } catch CoreError.Offline {
            offline = true
        } catch {
            say(error)
        }
    }

    /// A new chat, empty until its first question (in `folder`: a
    /// project's instructions and files are told from its first question).
    public func newChat(in folder: Int64 = 0) {
        stopFollowing()
        chat = 0
        title = ""
        turns = []
        more = false
        resetComposer()
        self.folder = folder
    }

    /// What belongs to the chat left behind: its Summary, attachments,
    /// branch point, queued question.
    private func resetComposer() {
        summary = nil
        editing = nil
        attached = []
        branching = nil
        queued = nil
        folder = 0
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
        // No watch once the account is gone (the app is signing out).
        guard watching == nil, let w = try? core.watch() else { return }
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

    func show(_ t: CopilotThread?) {
        turns = t?.turns ?? []
        more = t?.more ?? false
        if let t, !t.title.isEmpty { title = t.title }
    }

    /// The turns above the first one shown.
    public func older() async {
        guard let id = chat, more, id != 0 else { return }
        do { show(try await core.older(id: id)) } catch { say(error) }
    }

    /// Sends `text` in the chat open (a new chat when none is): at the
    /// chat's end, or after the answer Branch from here marked. While an
    /// answer is being written it waits in the queue and goes when that
    /// ends. The words come back to the field (`returned`) when Hearth
    /// refuses them.
    public func send(_ text: String) {
        let q = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty, !blind else { return }
        if writing {
            if queued == nil { queued = q }
            return
        }
        if chat == nil { newChat() }
        watch()
        let id = chat ?? 0
        let files = attached
        attached = []
        // The question's parts as plain values, the record made in the
        // task that sends it.
        let (model, ids, pictures, folder, after) = (self.model, files.map(\.id), self.pictures, self.folder, branching ?? 0)
        branching = nil
        start { [core] in
            let question = CopilotQuestion(
                text: q, model: model, attachments: ids, pictures: pictures, folder: folder, edit: 0, after: after)
            return try await core.send(chat: id, q: question)
        } refused: { [weak self] in
            self?.attached = files
            self?.returned = q
        }
    }

    /// Takes the queued question back (its words to the field).
    public func unqueue() {
        guard let q = queued else { return }
        queued = nil
        returned = q
    }

    /// Sends `text` as a new version of turn `key`'s question; the earlier
    /// version stays a version away (the arrows under the question).
    public func edit(_ key: Int64, _ text: String) {
        let q = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let id = chat, id != 0, !q.isEmpty, !writing else { return }
        let (model, pictures) = (self.model, self.pictures)
        editing = nil
        start { [core] in
            let question = CopilotQuestion(
                text: q, model: model, attachments: [], pictures: pictures, folder: 0, edit: key, after: 0)
            return try await core.send(chat: id, q: question)
        }
    }

    /// Edits the last question in place (the Up arrow in an empty field).
    public func editLast() {
        guard !writing, let t = turns.last, t.key > 0 else { return }
        editing = t.key
    }

    /// The next question follows turn `key`'s answer (Branch from here);
    /// nil: back to the chat's end.
    public func branch(from key: Int64?) {
        branching = key
    }

    /// Answers turn `key`'s question again, with `model` (nil: the
    /// composer's; Answer with another model names one).
    public func again(_ key: Int64, model other: String? = nil) {
        guard let id = chat else { return }
        let model = other ?? self.model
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

    /// Shows another version of a question (`message`) or another answer
    /// (`run`): Hearth keeps the choice, and the turns below follow it.
    public func show(message: Int64 = 0, run: Int64 = 0) async {
        guard let id = chat, id != 0, !writing, message != 0 || run != 0 else { return }
        do { show(try await core.show(chat: id, message: message, run: run)) } catch { say(error) }
    }

    /// Stops the answer being written; Hearth keeps what was written.
    public func stop() async {
        guard let id = chat, id != 0 else { return }
        do { try await core.stop(id: id) } catch { say(error) }
    }

    /// Starts a turn and follows it to its end; then the queued question
    /// goes.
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
            guard let self, self.followed == me else { return }
            self.writing = false
            if let q = self.queued {
                self.queued = nil
                self.send(q)
            }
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
            folder = 0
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
        updates += 1
        budgets?.copilotUpdated(in: ContinuousClock.now - began)
        onTaken()
    }

    /// Settings' Show steps.
    public func setSteps(_ s: CopilotSteps) async {
        prefs.steps = s
        do { prefs = try await core.setSteps(steps: s) } catch { say(error) }
    }

    /// The settings and models as the core keeps them (after Settings
    /// changed them).
    public func reloadPrefs() {
        prefs = (try? core.prefs()) ?? prefs
    }

    /// An answer's text with its numbered sources, for Copy.
    public func copyText(_ text: String, cited: [CopilotSource]) -> String {
        core.answerCopy(text: text, cited: cited)
    }

    /// The notice was shown.
    public func noticeSeen() { notice = nil }

    /// Shows a failure in its own words (read aloud's).
    public func failed(_ words: String) { notice = words }

    /// Shows `banner` for a few seconds (a newer one replaces it).
    func tell(_ banner: CopilotBanner) {
        self.banner = banner
        bannerShown += 1
        let me = bannerShown
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(banner.undo == nil ? 4 : 7))
            if let self, self.bannerShown == me { self.banner = nil }
        }
    }

    /// The banner was acted on or dismissed.
    public func bannerSeen() { banner = nil }

    /// Hearth answered a read again: a failure still told (a read while
    /// Hearth restarted) is over, so its notice goes rather than outlive
    /// the retry that succeeded.
    private func settled() {
        notice = nil
    }

    func say(_ error: any Error) {
        if case .Offline? = error as? CoreError {
            offline = true
            return
        }
        notice = CoreErrors.message(error)
    }
}

/// What was just done, for a moment: its words, and what its button does
/// (a Hearth link to show what was saved, or a chat whose deletion it
/// undoes).
public struct CopilotBanner: Equatable, Sendable {
    /// The words ("Saved Answer.pdf").
    public let text: String
    /// Show: a Hearth link (`/files/all/<path>`).
    public let link: String?
    /// Undo: the chat being deleted.
    public let undo: Int64?

    public init(text: String, link: String? = nil, undo: Int64? = nil) {
        self.text = text
        self.link = link
        self.undo = undo
    }
}
