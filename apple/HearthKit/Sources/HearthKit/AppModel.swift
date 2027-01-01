// The app's top state: signed out or signed in, and what the core reports.

import Foundation
import HearthCore
import Observation

/// Signed out or signed in, for the whole app, and Hearth's places over
/// the session. Made once per process over the core. The session itself
/// (sign-in, sign-out, the kept account) is ``SessionModel``'s, which
/// Hearth Talk's app model holds as well.
@MainActor
@Observable
public final class AppModel {
    public typealias Phase = SessionModel.Phase

    /// The session (sign-in, sign-out), shared in kind with Hearth Talk.
    public let session: SessionModel
    public var phase: Phase { session.phase }
    /// The model of the sign-in screen, new after each sign-out.
    public var signIn: SignInModel { session.signIn }
    /// The signed-in account's folders; nil while signed out.
    public private(set) var files: FilesModel?
    /// The signed-in account's Notes; nil while signed out or when the
    /// account has no Notes.
    public private(set) var notes: NotesModel?
    /// The Copilot, when the account has it on (CopilotModel).
    public private(set) var copilot: CopilotModel?
    /// The signed-in account's Library; nil while signed out or when the
    /// account has no Files (the Library comes with it).
    public private(set) var library: LibraryModel?
    /// The book open in the reader (a Library row or a file of Files),
    /// until the reader closes.
    public private(set) var reading: BookRequest?
    /// The signed-in account's Contacts and Calendar setup; nil while
    /// signed out.
    public private(set) var contactsSetup: ContactsSetupModel?
    /// Hearth's notifications (the bar's bell); nil while signed out.
    public private(set) var bell: NotificationsModel?
    /// The phone's side of the bell (the app icon's badge, the
    /// notifications the phone shows), set once at start; each account's
    /// bell uses it.
    @ObservationIgnored public var bellSystem: any BellSystem = NoBellSystem() {
        didSet { bell?.system = bellSystem }
    }
    /// Hearth needs a newer build of the app.
    public var updateRequired: Bool { session.updateRequired }
    /// The device's store could not be opened (a bug or a full disk).
    public var storeError: String? { session.storeError }
    /// A link to open, until the screen it goes to has opened it (a folder
    /// waits for sign-in; a public link needs none).
    public private(set) var route: LinkRoute?
    /// A web screen shown signed in (a web ticket made it).
    public private(set) var webScreen: WebScreen?
    /// Closing a page or changing accounts also retires a pending open.
    @ObservationIgnored private var webRequest: UUID?
    @ObservationIgnored private var webDocuments = Set<UUID>()
    @ObservationIgnored private var screensOver = Set<UUID>()
    @ObservationIgnored private var waitingLink: LinkRoute?
    /// A link waits for the document on screen, which is to save and
    /// close as Done or Close does (leaveTaken). Asked once per link: a
    /// document that has to stay (a failed save, a question to answer)
    /// keeps the link waiting.
    public private(set) var leaveAsked = false

    /// The document on screen has the request.
    public func leaveTaken() { leaveAsked = false }

    /// The newest incoming link waits for the active Office document to
    /// save and close. A previous sheet cannot release a new one.
    public func webDocument(_ id: UUID, active: Bool) {
        if active {
            webDocuments.insert(id)
            webRequest = nil
        } else if webDocuments.remove(id) != nil {
            followWaiting()
        }
    }

    /// A PDF or a web sheet covers the app, until it has gone: the system
    /// shows one such screen at a time, so a link's page asked for sooner
    /// would come up only after it was closed by hand.
    public func screenOver(_ id: UUID, active: Bool) {
        if active {
            screensOver.insert(id)
        } else if screensOver.remove(id) != nil {
            followWaiting()
        }
    }

    private var covered: Bool { pdf != nil || !screensOver.isEmpty || !webDocuments.isEmpty }

    private func wait(_ r: LinkRoute) {
        waitingLink = r
        leaveAsked = true
    }

    private func followWaiting() {
        guard !covered else { return }
        leaveAsked = false
        guard let next = waitingLink else { return }
        waitingLink = nil
        follow(next)
    }

    /// The PDF open on the PDF screen.
    public private(set) var pdf: PdfModel?
    /// A short message about something that could not be done (a web
    /// screen while offline), shown once.
    public private(set) var notice: String?

    @ObservationIgnored public let core: any HearthProtocol
    @ObservationIgnored private let events: AsyncStream<CoreEvent>
    /// The speed budgets' measurements (the views mark their steps).
    @ObservationIgnored public let budgets: Budgets
    /// Reads the links given to the app against Hearth's address.
    @ObservationIgnored public let links: LinkRouter
    /// What the app remembers per account (the Contacts and Calendar
    /// setup's offer and app password id).
    @ObservationIgnored private let store: any SettingsStore
    /// Told when an account signs in or the session ends: the platform's
    /// own pieces follow (the system Files app's domain, the background
    /// transfers).
    @ObservationIgnored public var sessionChanged: @MainActor (_ signedIn: Bool) -> Void = { _ in }
    /// The system's search notes are indexed into (Spotlight), set once at
    /// start; each account's Notes follows it.
    @ObservationIgnored public var notesIndexer: (any NotesIndexer)? {
        didSet { if let notesIndexer { notes?.indexInto(notesIndexer) } }
    }
    /// Told when Hearth wiped this device (O9, 401 `device_wiped`), before
    /// the sign-in shows: the platform deletes everything the app holds
    /// for the account that the core does not (DeviceWipe).
    @ObservationIgnored public var wipe: @MainActor () -> Void = {}
    /// Told when the device's lists of files may have changed (the start
    /// with a kept session, a sign-in, the core's change reports, a list
    /// read again from Hearth): the system's search index follows
    /// (SearchIndexer), in its own time.
    @ObservationIgnored public var filesChanged: @MainActor () -> Void = {}
    /// Told when the person stopped a transfer (the background transfers
    /// end the tasks still sending it).
    @ObservationIgnored public var transferStopped: @MainActor () -> Void = {}

    /// Opens signed in at once when a session is kept on the device, with
    /// the Files list read from the cache: the first frame needs no network.
    public init(core: any HearthProtocol, events: AsyncStream<CoreEvent>, budgets: Budgets, links: LinkRouter,
                store: any SettingsStore) {
        self.core = core
        self.events = events
        self.budgets = budgets
        self.links = links
        self.store = store
        session = SessionModel(core: core)
        if let kept = session.account {
            files = makeFiles()
            notes = makeNotes(kept)
            copilot = makeCopilot(kept)
            library = makeLibrary(kept)
            contactsSetup = ContactsSetupModel(core: core, store: store, userId: kept.userId)
            // The bell too: the check of a kept session with Hearth
            // (restore) reports no sign-in for the same account, so a
            // bell made only in signedIn was missing from every start
            // but the one right after signing in.
            bell = makeBell()
            budgets.coldStartBegan()
        }
        session.onSignedIn = { [weak self] account, _ in self?.signedIn(account) }
        session.onSignedOut = { [weak self] wiped in self?.signedOut(wiped: wiped) }
        session.onRestoreFailed = { [weak self] in self?.budgets.coldStartAbandoned() }
    }

    /// The signed-in account, if any.
    public var account: Account? { session.account }

    /// For the app's life (the root view's task): checks the kept session
    /// with Hearth and passes on what the core reports.
    public func run() async {
        // After the first frame (this is the root view's task), never
        // before it: the index is no part of the start.
        if account != nil { filesChanged() }
        await withDiscardingTaskGroup { group in
            group.addTask { await self.session.restore() }
            group.addTask { await self.listen() }
        }
    }

    /// A link given to the app (a universal link or the app's scheme).
    /// Answers whether it is one the app opens.
    @discardableResult
    public func open(_ url: URL, fromApp: Bool = false) -> Bool {
        if url.isFileURL { return take(file: url) }
        guard let r = links.route(url, fromApp: fromApp) else { return false }
        follow(r)
        return true
    }

    /// Goes where `r` leads: a link's route, or what the system's search
    /// and quick actions ask for (a file, Files' search, the scan).
    public func follow(_ r: LinkRoute) {
        if case .webScreen(let path) = r, let open = pdf, pdfEntry(path)?.path == open.entry.path {
            // The PDF open already.
            return
        }
        guard !covered else { wait(r); return }
        switch (r, phase) {
        case (.signInLink(let link), .signedOut):
            Task { await signIn.openLink(link) }
        case (.signInLink, .signedIn):
            // Already signed in: a sign-in link has nothing to do.
            break
        case (.webScreen(let path), .signedIn):
            openScreen(path)
        default:
            // Folders, files, the search, the scan and web screens wait
            // for sign-in; public links need none.
            route = r
        }
    }

    /// A document another app handed over ("Open in Hearth"), waiting
    /// for its folder: the root's sheet shows it while set.
    public var handedOver: OfficeImport?

    /// A file another app handed over: an office document, signed in,
    /// waits for its folder (handedOver); anything else is not taken.
    private func take(file url: URL) -> Bool {
        guard OfficeImport.accepts(url), let account else { return false }
        handedOver = OfficeImport(file: url, core: core, store: store, userId: account.userId)
        return true
    }

    /// The link by number last followed: a later one leaves it behind.
    @ObservationIgnored private var itemRequest: UUID?

    /// Follows a link by number: the file wherever Hearth has it now,
    /// opened over its folder as a link to its path is; gone is said.
    public func openItem(_ id: Int64) async {
        let request = UUID()
        itemRequest = request
        do {
            let path = try await core.filePathById(id: id)
            guard itemRequest == request else { return }
            if let path { follow(.folder(path)) } else { notice = "File not found" }
        } catch {
            if itemRequest == request { notice = CoreErrors.message(error) }
        }
    }

    /// A Hearth page from a link: a PDF's (`/pdf/<id>`) on the PDF screen
    /// when the device knows the file, any other as Hearth's web screen.
    private func openScreen(_ path: String) {
        if let entry = pdfEntry(path) {
            openPdf(entry)
        } else {
            Task { await openWeb(path) }
        }
    }

    /// Opens a screen of Hearth's that is not native yet, signed in.
    public func openWeb(_ path: String, title: String? = nil) async {
        guard account != nil else { return }
        guard webDocuments.isEmpty else { wait(.webScreen(path)); return }
        let request = UUID()
        webRequest = request
        do {
            let ticket = try await core.webTicket(next: path)
            guard webRequest == request else { return }
            webScreen = try WebScreen(ticket, title: title)
        } catch {
            guard webRequest == request else { return }
            notice = CoreErrors.message(error)
        }
    }

    /// The web screen was closed.
    public func webScreenClosed() {
        webRequest = nil
        webScreen = nil
    }

    /// Opens `entry` on the PDF screen (the one open stays when it is the same file).
    public func openPdf(_ entry: FileEntry, reading: Bool = false) {
        if pdf?.entry.path == entry.path { return }
        if pdf != nil {
            closePdf { [weak self] in self?.openPdf(entry, reading: reading) }
            return
        }
        let began = ContinuousClock.now
        let m = PdfModel(core: core, entry: entry, cacheDir: FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0])
        m.reading = reading
        m.opened = began
        m.budgets = budgets
        pdf = m
        Task { await m.open() }
    }

    public struct PdfCloseFailure: Identifiable {
        public let id = UUID()
        public let words: String
        fileprivate let document: UUID
        fileprivate let afterSave: (@MainActor () -> Void)?
    }

    public enum PdfCloseChoice { case retry, cancel, discard }

    public private(set) var pdfCloseFailure: PdfCloseFailure?

    /// A refusal or a failed save needs the original sheet to stay up.
    /// Drop any pending navigation if the session changed while saving.
    public func closePdf(afterSave: (@MainActor () -> Void)? = nil) {
        guard let m = pdf, pdfCloseFailure == nil else { return }
        Task {
            let result = await m.saveForClose()
            guard pdf === m else { return }
            switch result {
            case .saved:
                pdf = nil
                m.close()
                // A link that waited for this close goes before what the
                // close was for.
                if waitingLink == nil { afterSave?() } else { followWaiting() }
            case .failed(let words):
                pdfCloseFailure = PdfCloseFailure(words: words, document: m.id, afterSave: afterSave)
            case .stay:
                break
            }
        }
    }

    /// A late answer from an old alert must never dismiss another
    /// attempt, even if it failed with exactly the same message.
    public func answerPdfClose(_ choice: PdfCloseChoice, for failure: PdfCloseFailure) {
        guard pdfCloseFailure?.id == failure.id, let m = pdf, m.id == failure.document else { return }
        pdfCloseFailure = nil
        switch choice {
        case .retry:
            closePdf(afterSave: failure.afterSave)
        case .cancel:
            break
        case .discard:
            pdf = nil
            m.close()
            followWaiting()
        }
    }

    /// The file of a PDF's web address, `/pdf/<id>`, when on the device.
    private func pdfEntry(_ path: String) -> FileEntry? {
        let parts = path.split(separator: "?")[0].split(separator: "/")
        guard parts.count == 2, parts[0] == "pdf", let id = Int64(parts[1]) else { return nil }
        return (try? core.fileEntryById(id: id)) ?? nil
    }

    /// Something the app tried failed: shown once, in the core's words.
    public func failed(_ error: any Error) {
        notice = CoreErrors.message(error)
    }

    /// The notice was shown.
    public func noticeSeen() {
        notice = nil
    }

    /// Show in Files: the folder holding `path`, opened in Files as a link
    /// to it would be.
    public func showInFiles(_ path: String) {
        let parent = path.split(separator: "/").dropLast().joined(separator: "/")
        route = .folder("/" + parent)
    }

    /// The screen the route went to has opened it.
    public func routeOpened() {
        route = nil
    }

    /// Signs out at the person's request; Hearth ends the session and the
    /// device's copy of the account is removed.
    public func signOut() async {
        await session.signOut()
    }

    /// Reads the account again (apps, colour).
    public func refreshAccount() async {
        await session.refreshAccount()
    }

    private func listen() async {
        for await event in events {
            if session.handle(event) { continue }
            switch event {
            case .signedOut, .wiped: break
            case .folderChanged(let path):
                files?.folderChanged(path)
                filesChanged()
            case .transfersChanged:
                // A finished download changes a row's mark (on the device).
                files?.transfers.reload()
                files?.reloadShown()
                filesChanged()
            case .transferProgress(let id, let done, let size, let perSecond):
                files?.transfers.progress(id: id, done: done, size: size, perSecond: perSecond)
            }
        }
    }

    /// The account's files; a list read again from Hearth is a change
    /// of the device's lists.
    private func makeFiles() -> FilesModel {
        let files = FilesModel(core: core, budgets: budgets) { [weak self] in self?.filesChanged() }
        files.transfers.stopped = { [weak self] in self?.transferStopped() }
        return files
    }

    /// The Library for an account with Files.
    private func makeLibrary(_ account: Account) -> LibraryModel? {
        Navigation.places(account).contains { $0.destination == .library } ? LibraryModel(core: core, budgets: budgets) : nil
    }

    /// Opens a book in the reader.
    public func read(fileId: Int64, title: String) {
        reading = BookRequest(fileId: fileId, title: title)
    }

    /// The reader closed: the shelf shows the place and percent it saved.
    public func readerClosed() {
        reading = nil
        library?.reload()
    }

    /// Notes for an account that has them.
    private func makeNotes(_ account: Account) -> NotesModel? {
        guard Navigation.hasNotes(account) else { return nil }
        let n = NotesModel(core: core, budgets: budgets)
        if let notesIndexer { n.indexInto(notesIndexer) }
        return n
    }

    /// The Copilot for an account that has it on.
    private func makeCopilot(_ account: Account) -> CopilotModel? {
        guard Navigation.hasCopilot(account), let c = try? core.copilot() else { return nil }
        return CopilotModel(core: c, budgets: budgets)
    }

    /// The account's notifications; the last account's bell stops
    /// listening first.
    private func makeBell() -> NotificationsModel {
        bell?.stop()
        return NotificationsModel(core: core, system: bellSystem)
    }

    /// Another account signed in (or the first): its places.
    private func signedIn(_ account: Account) {
        webScreenClosed()
        files = makeFiles()
        notes?.stop()
        notes = makeNotes(account)
        copilot = makeCopilot(account)
        library = makeLibrary(account)
        reading = nil
        contactsSetup = ContactsSetupModel(core: core, store: store, userId: account.userId)
        bell = makeBell()
        sessionChanged(true)
        filesChanged()
        if case .webScreen(let path) = route {
            route = nil
            openScreen(path)
        }
    }

    /// The session ended. A wiped device (O9) first deletes the app's own
    /// data (DeviceWipe) and what the model keeps per account (the
    /// Contacts and Calendar setup's values, Office's last folder); the system's file roots go
    /// with the session (sessionChanged).
    private func signedOut(wiped: Bool) {
        waitingLink = nil
        leaveAsked = false
        webDocuments.removeAll()
        screensOver.removeAll()
        webScreenClosed()
        if wiped {
            wipe()
            store.removeAll(prefix: ContactsSetupModel.storePrefix)
            store.removeAll(prefix: OfficeImport.storePrefix)
        }
        budgets.coldStartAbandoned()
        pdfCloseFailure = nil
        pdf?.close()
        pdf = nil
        files = nil
        notes?.stop()
        notes = nil
        copilot = nil
        library = nil
        reading = nil
        // A document waiting for its folder was the person's: the next one
        // signed in is not asked where it goes.
        handedOver = nil
        contactsSetup = nil
        bell?.stop()
        bell = nil
        sessionChanged(false)
    }
}

/// A book asked for in the reader.
public struct BookRequest: Identifiable, Equatable, Sendable {
    public let fileId: Int64
    /// Its name until the book is read (the bar's title meanwhile).
    public let title: String
    public var id: Int64 { fileId }
}
