// The app's top state: signed out or signed in, and what the core reports.

import Foundation
import HearthCore
import Observation

/// Signed out or signed in, for the whole app. Made once per process over
/// the core. It never signs anyone out by itself: only the core's
/// `signed_out` (Hearth answering 401) or the person's own sign-out do.
@MainActor
@Observable
public final class AppModel {
    public enum Phase: Equatable, Sendable {
        case signedOut
        case signedIn(Account)
    }

    public private(set) var phase: Phase
    /// The model of the sign-in screen, new after each sign-out.
    public private(set) var signIn: SignInModel
    /// The signed-in account's folders; nil while signed out.
    public private(set) var files: FilesModel?
    /// The signed-in account's Contacts and Calendar setup; nil while
    /// signed out.
    public private(set) var contactsSetup: ContactsSetupModel?
    /// Hearth needs a newer build of the app.
    public private(set) var updateRequired = false
    /// The device's store could not be opened (a bug or a full disk).
    public private(set) var storeError: String?
    /// A link to open, until the screen it goes to has opened it (a folder
    /// waits for sign-in; a public link needs none).
    public private(set) var route: LinkRoute?
    /// A web screen shown signed in (a web ticket made it).
    public private(set) var webScreen: WebScreen?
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
    /// Told when Hearth wiped this device (O9, 401 `device_wiped`), before
    /// the sign-in shows: the platform deletes everything the app holds
    /// for the account that the core does not (DeviceWipe).
    @ObservationIgnored public var wipe: @MainActor () -> Void = {}
    /// Told when the device's lists of files may have changed (the start
    /// with a kept session, a sign-in, the core's change reports, a list
    /// read again from Hearth): the system's search index follows
    /// (SearchIndexer), in its own time.
    @ObservationIgnored public var filesChanged: @MainActor () -> Void = {}

    /// Opens signed in at once when a session is kept on the device, with
    /// the Files list read from the cache: the first frame needs no network.
    public init(core: any HearthProtocol, events: AsyncStream<CoreEvent>, budgets: Budgets, links: LinkRouter,
                store: any SettingsStore) {
        self.core = core
        self.events = events
        self.budgets = budgets
        self.links = links
        self.store = store
        var kept: Account?
        do {
            kept = try core.restoreKept()
        } catch {
            storeError = CoreErrors.message(error)
        }
        phase = kept.map(Phase.signedIn) ?? .signedOut
        // The sign-in model calls back into this one, which needs every
        // property set first: a model with no callback stands in for the
        // moment.
        signIn = SignInModel(core: core) { _ in }
        signIn = makeSignIn()
        if let kept {
            files = makeFiles()
            contactsSetup = ContactsSetupModel(core: core, store: store, userId: kept.userId)
            budgets.coldStartBegan()
        }
    }

    /// The signed-in account, if any.
    public var account: Account? {
        if case .signedIn(let a) = phase { a } else { nil }
    }

    /// For the app's life (the root view's task): checks the kept session
    /// with Hearth and passes on what the core reports.
    public func run() async {
        // After the first frame (this is the root view's task), never
        // before it: the index is no part of the start.
        if account != nil { filesChanged() }
        await withDiscardingTaskGroup { group in
            group.addTask { await self.restore() }
            group.addTask { await self.listen() }
        }
    }

    /// A link given to the app (a universal link or the app's scheme).
    /// Answers whether it is one the app opens.
    @discardableResult
    public func open(_ url: URL) -> Bool {
        guard let r = links.route(url) else { return false }
        follow(r)
        return true
    }

    /// Goes where `r` leads: a link's route, or what the system's search
    /// and quick actions ask for (a file, Files' search, the scan).
    public func follow(_ r: LinkRoute) {
        switch (r, phase) {
        case (.signInLink(let link), .signedOut):
            Task { await signIn.openLink(link) }
        case (.signInLink, .signedIn):
            // Already signed in: a sign-in link has nothing to do.
            break
        case (.webScreen(let path), .signedIn):
            Task { await openWeb(path) }
        default:
            // Folders, files, the search, the scan and web screens wait
            // for sign-in; public links need none.
            route = r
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
        await core.signOut()
        signedOut()
    }

    /// Reads the account again (apps, colour).
    public func refreshAccount() async {
        guard case .signedIn = phase, let a = try? await core.refreshAccount() else { return }
        if case .signedIn = phase { phase = .signedIn(a) }
    }

    private func restore() async {
        do {
            let restored = try await core.restore()
            switch (restored.account, phase) {
            case (let a?, _): signedIn(a)
            case (nil, .signedIn): signedOut()
            case (nil, .signedOut): break
            }
        } catch CoreError.UpdateRequired {
            updateRequired = true
        } catch {
            // Not reachable with no account kept: the sign-in screen says
            // so when the person tries.
            budgets.coldStartAbandoned()
        }
    }

    private func listen() async {
        for await event in events {
            switch event {
            case .signedOut: signedOut()
            case .wiped:
                // The app's own (DeviceWipe), then what the model keeps.
                wipe()
                wiped()
            case .folderChanged(let path):
                files?.folderChanged(path)
                filesChanged()
            case .transfersChanged:
                // A finished download changes a row's mark (on the device).
                files?.transfers.reload()
                files?.reloadShown()
                filesChanged()
            case .transferProgress(let id, let done, let size): files?.transfers.progress(id: id, done: done, size: size)
            }
        }
    }

    /// The account's files; a list read again from Hearth is a change
    /// of the device's lists.
    private func makeFiles() -> FilesModel {
        FilesModel(core: core, budgets: budgets) { [weak self] in self?.filesChanged() }
    }

    private func makeSignIn() -> SignInModel {
        SignInModel(core: core) { [weak self] in self?.signedIn($0) }
    }

    private func signedIn(_ account: Account) {
        if case .signedIn(let current) = phase, current.userId == account.userId {
            phase = .signedIn(account)
            return
        }
        files = makeFiles()
        contactsSetup = ContactsSetupModel(core: core, store: store, userId: account.userId)
        phase = .signedIn(account)
        sessionChanged(true)
        filesChanged()
        if case .webScreen(let path) = route {
            route = nil
            Task { await openWeb(path) }
        }
    }

    /// Hearth wiped this device: what the app keeps per account (the
    /// Contacts and Calendar setup's values) goes too, then sign-in. The
    /// system's file roots go with the session (sessionChanged).
    private func wiped() {
        store.removeAll(prefix: ContactsSetupModel.storePrefix)
        signedOut()
    }

    private func signedOut() {
        budgets.coldStartAbandoned()
        files = nil
        contactsSetup = nil
        signIn = makeSignIn()
        phase = .signedOut
        sessionChanged(false)
    }
}
