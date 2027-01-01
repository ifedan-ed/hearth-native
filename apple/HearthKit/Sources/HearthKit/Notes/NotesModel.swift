// Notes' lists: the notebooks and sections, a list of pages grouped as
// Apple Notes groups them, search, and what is done to a page from a list
// (new, pin, move, delete). Drawn from the device in the first frame;
// Hearth's answer follows behind (the core's notes_refresh). Notebooks
// and sections made, renamed, moved and deleted: NotesFolders.swift.
// Tags: NotesTags.swift.

import Foundation
import HearthCore
import Observation

/// Which pages a list shows.
public enum NotesScope: Hashable, Sendable {
    /// Every page.
    case all
    /// A notebook's pages.
    case notebook(Int64)
    /// A section's pages.
    case section(Int64)
    /// A tag's pages (without `#`).
    case tag(String)

    var arg: NoteScopeArg {
        switch self {
        case .all: .all
        case .notebook(let id): .notebook(id: id)
        case .section(let id): .section(id: id)
        case .tag(let tag): .tag(tag: tag)
        }
    }
}

/// A group of a list ("Today") with its rows, in order.
public struct NotesGroup: Identifiable, Equatable, Sendable {
    /// The heading; also the group's identity in the list.
    public let title: String
    public let rows: [NoteRow]
    public var id: String { title }
}

/// The Notes place's state, made once per signed-in account. It listens
/// to the core's Notes events for its life and hands an open page's
/// changes to that page's ``NoteSession``.
@MainActor
@Observable
public final class NotesModel {
    /// How many rows a list reads at a time from the device.
    public static let pageSize: UInt32 = 200

    /// The notebooks with their sections.
    public private(set) var books: [NoteBookInfo] = []
    /// Every tag with its number of pages, by name.
    public internal(set) var tags: [NoteTagInfo] = []
    /// A tag's pages are being asked for.
    public internal(set) var loadingTag = false
    /// Tags renamed here, by their old name in small letters: a view still
    /// holding the old one shows the new (``current(_:)``).
    var renamedTags: [String: String] = [:]
    /// The list shown.
    public private(set) var scope: NotesScope = .all
    /// Its rows, grouped.
    public private(set) var groups: [NotesGroup] = []
    /// How many pages the list has in all.
    public private(set) var count = 0
    /// Bumped when the pages were read again: the folders' counts are asked
    /// of the device as they are drawn, and nothing else says they changed.
    private var counted = 0
    /// Hearth is being asked, or could not be.
    public private(set) var status: FolderModel.Status = .idle
    /// The search's text and what it found: on the device as typed, then
    /// Hearth's answer (pages the device's words do not hold too).
    public private(set) var query = ""
    public private(set) var found: [NoteRow] = []
    /// A short message about something that could not be done, shown once.
    public internal(set) var notice: String?
    /// Bumped when a pin changes (an open note's menu reads it).
    public private(set) var pinsChanged = 0
    /// The inbox's section (Quick Notes) as the device knows it, read with
    /// each list: 0 until Hearth has made it (its pages are listed with
    /// section 0 till then).
    public private(set) var inbox: Int64 = 0
    /// The folder change being asked about (a name, a place, a
    /// confirmation): one at a time, shown by the place's root view.
    public var editing: FolderEdit?

    /// The diary shown, while ``showsDiary``.
    public let diary: DiaryModel
    /// A day's page is being asked for.
    public private(set) var openingDay = false
    /// A diary just made, for the place's root view to show.
    public var toShow: NotesScope?

    @ObservationIgnored public let core: any HearthProtocol
    @ObservationIgnored public let format: NoteFormat
    @ObservationIgnored let budgets: Budgets?
    /// The clock (fixed in tests).
    @ObservationIgnored let now: () -> Date
    @ObservationIgnored private var rows: [NoteRow] = []
    @ObservationIgnored private var listening: Task<Void, Never>?
    @ObservationIgnored private var asking: Task<Void, Never>?
    /// The refresh under way, and when Hearth last answered one.
    @ObservationIgnored private var refreshing: Task<Void, Never>?
    @ObservationIgnored private var refreshedAt: ContinuousClock.Instant?
    /// The clock ``fresh`` is measured on (moved by hand in tests).
    @ObservationIgnored var clock: () -> ContinuousClock.Instant = { ContinuousClock.now }
    /// The system's search, kept in step with the device's notes (nil:
    /// none, as in tests).
    @ObservationIgnored private var index: NotesIndexSync?
    /// Keep a note out of lists and Spotlight while its deletion crosses to the core.
    @ObservationIgnored private var deleting: Set<String> = []
    /// The pages open in an editor, by id (weakly: an editor that went
    /// away is not kept alive by the list).
    @ObservationIgnored private var open: [String: WeakSession] = [:]
    /// Notebooks and sections made offline that Hearth has made since:
    /// placeholder to Hearth's id, so a view still holding the placeholder
    /// shows the folder (``current(_:)``).
    @ObservationIgnored var made: [Int64: Int64] = [:]
    /// Pages made on the device that Hearth has made since, likewise: a
    /// note come back to by the id it was opened with.
    @ObservationIgnored private var madePages: [String: String] = [:]

    public init(core: any HearthProtocol, format: NoteFormat = NoteFormat(), budgets: Budgets? = nil,
                now: @escaping () -> Date = Date.init) {
        self.core = core
        self.format = format
        self.budgets = budgets
        self.now = now
        diary = DiaryModel(core: core, format: format, now: now)
        let events = NotesEvents()
        core.notesObserve(observer: events)
        let stream = events.stream
        listening = Task { [weak self] in
            for await event in stream {
                guard let self else { return }
                self.handle(event)
            }
        }
        books = (try? core.notesBooks()) ?? []
        reloadTags()
    }

    /// Notes go to the system's search from now on (the app sets it once).
    public func indexInto(_ indexer: NotesIndexer) {
        index = NotesIndexSync(indexer: indexer)
        reindex()
    }

    /// Stops listening (sign-out, wipe): the system's search forgets every
    /// note.
    public func stop() {
        listening?.cancel()
        asking?.cancel()
        index?.clear()
        index = nil
    }

    /// The system's search brought up to date from the device.
    private func reindex() {
        let date = now()
        index?.pass(core: core, nowMs: Self.ms(date), offset: format.utcOffsetMinutes(at: date), excluding: deleting)
    }

    // MARK: Lists

    /// Shows a list from the device at once (the first frame needs no
    /// network); `refresh` brings it up to date behind.
    public func show(_ scope: NotesScope) {
        self.scope = current(scope)
        // Another list of the same pages: the counts stand, and the folders
        // under a list being pushed are not drawn again.
        readRows(limit: max(Self.pageSize, UInt32(rows.count)))
    }

    /// Reads the shown list again from the device, as many rows as were
    /// shown (at least a page).
    public func reload() {
        counted += 1
        reloadTags()
        readRows(limit: max(Self.pageSize, UInt32(rows.count)))
    }

    private func readRows(limit: UInt32) {
        let began = ContinuousClock.now
        let date = now()
        let read = (try? core.notesList(scope: scope.arg, limit: limit, offset: 0, nowMs: Self.ms(date),
                                        utcOffsetMin: format.utcOffsetMinutes(at: date))) ?? []
        rows = deleting.isEmpty ? read : read.filter { !deleting.contains($0.id) }
        // A delete can still be waiting for the store or just for Hearth.
        let hidden = read.count - rows.count
        count = max(0, Int((try? core.notesCount(scope: scope.arg)) ?? UInt32(read.count)) - hidden)
        inbox = (try? core.notesInbox()) ?? 0
        groups = Self.grouped(rows, format)
        if let book = diary(of: scope), case .section(let id) = scope {
            diary.read(id, canEdit: book.canEdit, without: deleting)
        }
        budgets?.notesListed(rows: read.count, in: ContinuousClock.now - began)
    }

    /// Reads the next rows of a long list (the last row came into view).
    public func more() {
        guard rows.count < count else { return }
        // Include the last visible row. A swipe can shorten the list before
        // the store changes, and a store change can beat its list event.
        guard let last = rows.last else {
            readRows(limit: Self.pageSize + UInt32(deleting.count))
            return
        }
        let date = now()
        guard let page = try? core.notesList(scope: scope.arg, limit: Self.pageSize + 1, offset: UInt32(rows.count - 1),
                                             nowMs: Self.ms(date), utcOffsetMin: format.utcOffsetMinutes(at: date)) else { return }
        let next = page.dropFirst()
        let ids = Set(next.map(\.id))
        if page.first?.id != last.id || !ids.isDisjoint(with: deleting) || rows.contains(where: { ids.contains($0.id) }) {
            // Read one consistent prefix, including the requested page.
            readRows(limit: Self.pageSize + UInt32(rows.count + deleting.count))
        } else if !next.isEmpty {
            rows += next
            groups = Self.grouped(rows, format)
        }
    }

    /// How long Hearth's answer stands before a list coming into view
    /// asks again. A refresh reads the notebooks and every section's
    /// pages (a request per section): asked on every list shown, a
    /// person with many sections sent hundreds of requests by walking
    /// through their folders.
    public static let fresh: Duration = .seconds(30)

    /// Brings Notes up to date with Hearth; the lists follow by the core's
    /// event. Asked while a refresh is under way, it waits for that one
    /// (the list and the folders both ask as they appear).
    public func refresh() async {
        if let under = refreshing {
            await under.value
            return
        }
        let task = Task { await self.refreshNow() }
        refreshing = task
        await task.value
        refreshing = nil
    }

    /// The lists and the folders on screen, counted per view.
    @ObservationIgnored private var listsOnScreen = 0

    /// A list or the folders came on screen: while the app is in front,
    /// the core brings Notes up to date whenever Hearth says files changed
    /// (pages are files), and the lists redraw on its word.
    public func listShown() {
        listsOnScreen += 1
        core.notesWatch(shown: true)
    }

    /// A list or the folders left the screen.
    public func listHidden() {
        listsOnScreen = max(0, listsOnScreen - 1)
        if listsOnScreen == 0 { core.notesWatch(shown: false) }
    }

    /// A list or the folders came into view: Hearth is asked unless its
    /// answer is newer than ``fresh`` (pulling the list down always asks).
    public func refreshIfStale() async {
        if let at = refreshedAt, clock() - at < Self.fresh { return }
        await refresh()
    }

    private func refreshNow() async {
        status = .refreshing
        do {
            try await core.notesRefresh()
            status = .idle
            refreshedAt = clock()
        } catch CoreError.Offline {
            status = .offline
        } catch {
            status = .failed(CoreErrors.message(error))
        }
        reloadBooks()
    }

    /// The section a new note made in a list goes into: the section
    /// shown, a notebook's first section, or nil in All Notes and a tag (the core
    /// chooses: the default folder, Notes).
    public func section(for scope: NotesScope) -> Int64? {
        switch current(scope) {
        case .all: nil
        case .notebook(let id): books.first { $0.id == id }?.sections.first?.id
        case .section(let id): id
        case .tag: nil
        }
    }

    /// The notebooks again from the device. Set only when they changed:
    /// every view that reads them (the iPhone's Notes root among them)
    /// is drawn again on a set, a note opening under it too.
    func reloadBooks() {
        let read = (try? core.notesBooks()) ?? books
        if read != books { books = read }
    }

    /// The shown list's scope kept on a folder that still exists (a
    /// placeholder made on Hearth, or the folder deleted); set only when
    /// it changed, as the notebooks are.
    private func keepScope() {
        let kept = current(scope)
        if kept != scope { scope = kept }
    }

    /// How many pages a notebook, section or tag has (the folders' counts).
    public func count(of scope: NotesScope) -> Int {
        _ = counted
        if case .tag(let tag) = scope {
            return Int(tags.first { $0.tag.lowercased() == tag.lowercased() }?.count ?? 0)
        }
        return Int((try? core.notesCount(scope: scope.arg)) ?? 0)
    }

    /// The shown list's name: "All Notes", a notebook's, a section's or
    /// "#tag".
    public func title(of scope: NotesScope) -> String {
        switch current(scope) {
        case .all: return "All Notes"
        case .notebook(let id): return books.first { $0.id == id }?.name ?? "Notes"
        case .section(let id):
            // A diary goes by its own name: its one section is all of it.
            return diary(of: .section(id))?.name ?? books.lazy.flatMap(\.sections).first { $0.id == id }?.name ?? "Notes"
        case .tag(let tag): return "#\(tag)"
        }
    }

    /// Whether the shown list's rows name their section (a list of more
    /// than one section's pages).
    public var showsSection: Bool {
        if case .section = scope { false } else { true }
    }

    /// Rows in runs of the same group, in the list's order (pinned first,
    /// then newest: the core's).
    static func grouped(_ rows: [NoteRow], _ format: NoteFormat) -> [NotesGroup] {
        var out: [NotesGroup] = []
        var current: (NoteGroup, [NoteRow])?
        for row in rows {
            if let c = current, c.0 == row.group {
                current = (c.0, c.1 + [row])
            } else {
                if let c = current { out.append(NotesGroup(title: format.title(c.0), rows: c.1)) }
                current = (row.group, [row])
            }
        }
        if let c = current { out.append(NotesGroup(title: format.title(c.0), rows: c.1)) }
        return out
    }

    // MARK: Search

    /// The search field's text changed: the device's matches at once,
    /// Hearth's after a pause.
    public func search(_ text: String) {
        query = text
        asking?.cancel()
        let q = text.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else {
            found = []
            return
        }
        let date = now()
        found = (try? core.notesSearch(query: q, nowMs: Self.ms(date), utcOffsetMin: format.utcOffsetMinutes(at: date))) ?? []
        asking = Task { [weak self] in
            try? await Task.sleep(for: SearchModel.pause)
            guard !Task.isCancelled else { return }
            await self?.askHearth(q)
        }
    }

    /// Asks Hearth now (the field's submit): its matches join the
    /// device's, which stay first.
    public func askHearth(_ q: String) async {
        let date = now()
        guard let theirs = try? await core.notesSearchHearth(query: q, nowMs: Self.ms(date),
                                                              utcOffsetMin: format.utcOffsetMinutes(at: date)),
              q == query.trimmingCharacters(in: .whitespaces) else { return }
        let seen = Set(found.map(\.id))
        found += theirs.filter { !seen.contains($0.id) }
    }

    // MARK: Pages

    /// A new note (a Quick Note with `quick`), on the device at once.
    /// Answers its id to open, or nil (the notice says why).
    public func newNote(quick: Bool = false, section: Int64? = nil) async -> String? {
        do {
            return try await core.notesNew(section: section, quick: quick)
        } catch {
            notice = CoreErrors.message(error)
            return nil
        }
    }

    /// Whether a row is in the inbox (where a swipe files it into a
    /// notebook).
    public func inInbox(_ row: NoteRow) -> Bool {
        row.sectionId == 0 || row.sectionId == inbox
    }

    /// Quick capture: what was captured becomes a page in the inbox, on
    /// the device at once (offline too); it is sent to Hearth behind, its
    /// pictures, recording and links' titles following. Answers the
    /// page's id, or nil (the notice says why).
    @discardableResult
    public func capture(_ draft: NoteCapture) -> String? {
        let date = now()
        let input = NoteCaptureInput(text: draft.text, links: draft.links, pictures: draft.pictures.map(\.path),
                                     voice: draft.voice?.path ?? "", transcript: draft.transcript,
                                     nowMs: Self.ms(date), utcOffsetMin: format.utcOffsetMinutes(at: date))
        do {
            let id = try core.notesCapture(capture: input)
            reload()
            let core = self.core
            Task { try? await core.notesSendPending() }
            return id
        } catch {
            notice = CoreErrors.message(error)
            return nil
        }
    }

    /// Whether a page is pinned on this device.
    public func isPinned(_ id: String) -> Bool {
        _ = pinsChanged
        let date = now()
        return (try? core.notesRow(id: id, nowMs: Self.ms(date), utcOffsetMin: format.utcOffsetMinutes(at: date)))?.pinned ?? false
    }

    /// Pins or unpins a page on this device.
    public func pin(_ id: String, _ on: Bool) {
        do {
            try core.notesPin(id: id, on: on)
            pinsChanged += 1
            reload()
        } catch {
            notice = CoreErrors.message(error)
        }
    }

    /// Deletes a page (to Hearth's trash; queued offline). The row goes
    /// at once.
    public func delete(_ id: String) async {
        guard deleting.insert(id).inserted else { return }
        if let position = rows.firstIndex(where: { $0.id == id }) {
            rows.remove(at: position)
            groups = Self.grouped(rows, format)
            count = max(0, count - 1)
        }
        index?.removed(id)
        do {
            try await core.notesDelete(id: id)
        } catch {
            let date = now()
            index?.recover(id, core: core, nowMs: Self.ms(date), offset: format.utcOffsetMinutes(at: date))
            notice = CoreErrors.message(error)
        }
        deleting.remove(id)
        reload()
    }

    /// Moves a page into another section.
    public func move(_ id: String, to section: Int64) async {
        do {
            try await core.notesMove(id: id, section: section)
        } catch {
            notice = CoreErrors.message(error)
        }
        reload()
    }

    /// Something done from a note could not be (a file not stored): said
    /// once.
    public func failed(_ message: String) {
        notice = message
    }

    /// The notice was shown.
    public func noticeSeen() {
        notice = nil
    }

    // MARK: The diary

    /// The list shown is a diary: its calendar and months take the list's
    /// place.
    public var showsDiary: Bool { diary(of: scope) != nil }

    /// Today's page of the diary shown, made when there is none (offline:
    /// on the device). Answers its id to open, or nil (the notice says
    /// why).
    public func openToday() async -> String? { await openDay(diary.todayNow()) }

    /// A day's page of the diary shown; answers as ``openToday()``.
    public func openDay(_ day: DiaryDay) async -> String? {
        guard !openingDay else { return nil }
        openingDay = true
        defer { openingDay = false }
        do {
            let id = try await core.notesOpenDay(section: diary.section, day: day.description)
            reload()
            return id
        } catch {
            notice = CoreErrors.message(error)
            return nil
        }
    }

    /// Waits for the next day, then marks it in the diary shown.
    public func nextDay() async {
        try? await Task.sleep(for: .seconds(diary.toTomorrow()))
        guard !Task.isCancelled else { return }
        reload()
    }

    // MARK: Open pages

    /// Opens a page from the device: its editor's session, registered so
    /// changes from elsewhere reach it.
    public func open(_ id: String) throws -> NoteSession {
        let began = ContinuousClock.now
        let session = try NoteSession(editor: core.notesOpen(id: madePages[id] ?? id), core: core)
        open[session.id] = WeakSession(session)
        session.headed(heading(of: session.id))
        session.opened = began
        session.budgets = budgets
        return session
    }

    /// What heads a page whose title nobody types: a diary's day, by its
    /// written date.
    private func heading(of id: String) -> String? {
        let date = now()
        let row = try? core.notesRow(id: id, nowMs: Self.ms(date), utcOffsetMin: format.utcOffsetMinutes(at: date))
        return format.label(row?.day)
    }

    private func handle(_ event: NotesEvent) {
        switch event {
        case .listChanged:
            reloadBooks()
            keepScope()
            reload()
            reindex()
            for (id, page) in open where page.session?.heading != nil { page.session?.headed(heading(of: id)) }
            for page in open.values { page.session?.readTags() }
            if !query.isEmpty { search(query) }
        case .pageChanged(let id):
            open[id]?.session?.remoteChanged()
        case .renamed(let from, let to):
            madePages[from] = to
            if let s = open.removeValue(forKey: from) {
                open[to] = s
                s.session?.renamed(to: to)
            }
        case .folderMade(let from, let to):
            // The device's store has Hearth's id already.
            made[from] = to
            diary.follow(from, to: to)
            reloadBooks()
            keepScope()
        }
        open = open.filter { $0.value.session != nil }
    }

    static func ms(_ date: Date) -> Int64 {
        Int64((date.timeIntervalSince1970 * 1000).rounded())
    }
}

/// An open page's session, held weakly.
@MainActor
private struct WeakSession {
    weak var session: NoteSession?
    init(_ s: NoteSession) { session = s }
}
