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
    /// The signed-in account's Contacts and Calendar setup; nil while
    /// signed out.
    public private(set) var contactsSetup: ContactsSetupModel?
    /// Hearth needs a newer build of the app.
    public var updateRequired: Bool { session.updateRequired }
    /// The device's store could not be opened (a bug or a full disk).
    public var storeError: String? { session.storeError }
    /// A link to open, until the screen it goes to has opened it (a folder
    /// waits for sign-in; a public link needs none).
    public private(set) var route: LinkRoute?
    /// A web screen shown signed in (a web ticket made it).
    public private(set) var webScreen: WebScreen?
    /// The PDF open on the PDF screen.
    public private(set) var pdf: PdfModel?
    /// A short message about something that could not be done (a web
    /// screen while offline), shown once.
    public private(set) var notice: String?

    /// The in-app updater's row (an ad hoc iOS build only; nil otherwise),
    /// set once at start.
    public var updates: UpdateModel?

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
            files = FilesModel(core: core, budgets: budgets)
            notes = makeNotes(kept)
            contactsSetup = ContactsSetupModel(core: core, store: store, userId: kept.userId)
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
        await withDiscardingTaskGroup { group in
            group.addTask { await self.session.restore() }
            group.addTask { await self.listen() }
        }
    }

    /// A link given to the app (a universal link or the app's scheme).
    /// Answers whether it is one the app opens.
    @discardableResult
    public func open(_ url: URL) -> Bool {
        guard let r = links.route(url) else { return false }
        switch (r, phase) {
        case (.signInLink(let link), .signedOut):
            Task { await signIn.openLink(link) }
        case (.signInLink, .signedIn):
            // Already signed in: a sign-in link has nothing to do.
            break
        case (.webScreen(let path), .signedIn):
            openScreen(path)
        default:
            // Folders and web screens wait for sign-in; public links need none.
            route = r
        }
        return true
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
        do {
            webScreen = try WebScreen(try await core.webTicket(next: path), title: title)
        } catch {
            notice = CoreErrors.message(error)
        }
    }

    /// The web screen was closed.
    public func webScreenClosed() {
        webScreen = nil
    }

    /// Opens `entry` on the PDF screen (the one open stays when it is the same file).
    public func openPdf(_ entry: FileEntry) {
        if pdf?.entry.path == entry.path { return }
        pdf?.close()
        let began = ContinuousClock.now
        let m = PdfModel(core: core, entry: entry, cacheDir: FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0])
        m.opened = began
        m.budgets = budgets
        pdf = m
        Task { await m.open() }
    }

    /// The PDF screen closes: it goes at once, its edits are saved behind.
    public func closePdf() {
        guard let m = pdf else { return }
        pdf = nil
        Task {
            await m.save()
            m.close()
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
            case .folderChanged(let path): files?.folderChanged(path)
            case .transfersChanged:
                // A finished download changes a row's mark (on the device).
                files?.transfers.reload()
                files?.reloadShown()
            case .transferProgress(let id, let done, let size): files?.transfers.progress(id: id, done: done, size: size)
            }
        }
    }

    /// Notes for an account that has them.
    private func makeNotes(_ account: Account) -> NotesModel? {
        guard Navigation.hasNotes(account) else { return nil }
        let n = NotesModel(core: core, budgets: budgets)
        if let notesIndexer { n.indexInto(notesIndexer) }
        return n
    }

    /// Another account signed in (or the first): its places.
    private func signedIn(_ account: Account) {
        files = FilesModel(core: core, budgets: budgets)
        notes?.stop()
        notes = makeNotes(account)
        contactsSetup = ContactsSetupModel(core: core, store: store, userId: account.userId)
        sessionChanged(true)
        if case .webScreen(let path) = route {
            route = nil
            openScreen(path)
        }
    }

    /// The session ended. A wiped device (O9) first deletes the app's own
    /// data (DeviceWipe) and what the model keeps per account (the
    /// Contacts and Calendar setup's values); the system's file roots go
    /// with the session (sessionChanged).
    private func signedOut(wiped: Bool) {
        if wiped {
            wipe()
            store.removeAll(prefix: ContactsSetupModel.storePrefix)
        }
        budgets.coldStartAbandoned()
        pdf?.close()
        pdf = nil
        files = nil
        notes?.stop()
        notes = nil
        contactsSetup = nil
        sessionChanged(false)
    }
}
