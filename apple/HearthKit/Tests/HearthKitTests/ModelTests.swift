// The view models over a core in memory.

import Foundation
import HearthCore
import Testing
@testable import HearthKit

@MainActor
struct AppModelTests {
    @Test(.timeLimit(.minutes(1))) func endingTheSessionClosesThePageAndRetiresPendingOpens() async {
        let core = FakeCore()
        core.kept = account(apps: ["files", "spaces"])
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        await app.openWeb("/spaces")
        #expect(app.webScreen != nil)
        let (entered, enter) = AsyncStream<Void>.makeStream()
        let (gate, resume) = AsyncStream<Void>.makeStream()
        core.ticketHeld = {
            enter.yield()
            for await _ in gate { break }
        }
        let opening = Task { await app.openWeb("/spaces/studio/libraries/8") }
        for await _ in entered { break }
        await app.signOut()
        #expect(app.webScreen == nil)
        resume.yield()
        await opening.value
        #expect(app.webScreen == nil && app.notice == nil)
    }

    @Test func outsideLinksWaitForTheDocumentAndStayWithTheSession() async throws {
        let core = FakeCore()
        core.kept = account(apps: ["files"])
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        await app.openWeb("/office/12")
        let first = UUID()
        app.webDocument(first, active: true)
        app.follow(.folder("/Documents"))
        await app.openWeb("/calendar")
        #expect(app.route == nil)
        // The document is asked to close for the links, once.
        #expect(app.leaveAsked)
        app.leaveTaken()
        #expect(!app.leaveAsked)
        #expect(core.requestedWebPath == "/office/12")
        app.webScreenClosed()
        app.webDocument(first, active: false)
        try await until { core.requestedWebPath == "/calendar" }

        let second = UUID()
        app.webDocument(second, active: true)
        app.follow(.folder("/Documents"))
        app.webDocument(first, active: false)
        #expect(app.route == nil)
        await app.signOut()
        app.webDocument(second, active: false)
        #expect(app.route == nil && !app.leaveAsked)
    }

    /// A shared link opened over a PDF: the PDF is asked to close, and the
    /// link's page shows once the PDF's screen has gone, never under it.
    @Test func aLinkClosesThePdfAndThenOpens() async throws {
        let core = FakeCore()
        core.kept = account(apps: ["files"])
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        app.openPdf(entry("/a.pdf"))
        let screen = UUID()
        app.screenOver(screen, active: true)
        let share = try #require(URL(string: "https://hearth.test/s/abc123"))
        #expect(app.open(share))
        #expect(app.route == nil && app.leaveAsked)
        app.leaveTaken()
        app.closePdf()
        try await until { app.pdf == nil }
        #expect(app.route == nil)
        app.screenOver(screen, active: false)
        #expect(app.route == .publicLink(share))
        #expect(!app.leaveAsked)
    }

    /// A Quick Note asked for by the widget over an open photo: the photo
    /// is asked to close, and the note comes once it has gone.
    @Test func aNoteAskedForOverAViewerWaitsForItToGo() throws {
        let core = FakeCore()
        core.kept = account(apps: ["files", "notes"])
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        let photo = UUID()
        app.screenOver(photo, active: true)
        app.follow(.newNote(quick: true))
        #expect(app.route == nil && app.leaveAsked)
        app.leaveTaken()
        app.screenOver(photo, active: false)
        #expect(app.route == .newNote(quick: true))
        #expect(!app.leaveAsked)
    }

    @Test func aLibraryUsesItsOwnGrantEvenWhenFilesAlreadyKnowsTheId() async throws {
        let core = FakeCore()
        core.kept = account(apps: ["files", "spaces"])
        core.rows["/"] = [entry("/draft.pdf")]
        let id = try #require(core.rows["/"]?.first?.id)
        let path = "/spaces/studio/libraries/8?file=policy.pdf&expectedFileId=\(id)&expectedEtag=a%2Bb#page=2"
        let url = try #require(links.webAddress(path))
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        let current = try #require(app.account)
        #expect(Navigation.hasSpaces(current))
        #expect(!Navigation.hasSpaces(account(apps: ["files"])))
        #expect(Navigation.webPlaces(current).isEmpty)
        // An offline open must report the missing connection. A local
        // file with the same id can contain an unapproved draft.
        core.ticket = nil
        #expect(app.open(url, fromApp: true))
        try await until { app.notice != nil }
        #expect(app.notice == CoreErrors.message(CoreError.Offline))
        #expect(core.requestedWebPath == path)
        #expect(app.webScreen == nil && app.pdf == nil)
    }

    @Test func opensSignedInFromTheKeptSessionAndMeasuresTheColdStart() async {
        let core = FakeCore()
        core.kept = account()
        core.rows["/"] = [entry("/Docs", dir: true), entry("/a.txt")]
        let seen = Box<[BudgetMeasurement]>([])
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(seen), links: links, store: MemoryStore())
        #expect(app.phase == .signedIn(account()))
        let root = app.files!.root
        #expect(root.count == 2 && root.entry(at: 0)?.name == "Docs")
        root.rowAppeared(at: 0)
        #expect(seen.value.count == 2)
        guard case .coldStartToFiles(let total, let main) = seen.value.last else {
            Issue.record("no cold start measured")
            return
        }
        #expect(total == .milliseconds(120) && main < .seconds(1))
    }

    @Test(.timeLimit(.minutes(1))) func signsOutOnlyWhenTheCoreSaysSo() async {
        let core = FakeCore()
        core.kept = account()
        core.restored = Restored(account: account(), offline: true)
        let events = CoreEvents()
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        // Offline at start: still signed in.
        try? await Task.sleep(for: .milliseconds(50))
        #expect(app.account != nil)
        events.signedOut()
        // Waited for on the model's state, not a clock: the event goes
        // through the run loop's task, which a busy machine may start late
        // (a 5 s wait ran out once at load 55).
        await observed { app.phase == .signedOut && app.files == nil }
        #expect(app.phase == .signedOut && app.files == nil)
        run.cancel()
    }

    /// A document handed over waits for its folder; the session ends
    /// first: the next person signed in is not asked where it goes.
    @Test(.timeLimit(.minutes(1))) func aDocumentHandedOverGoesWithTheSession() async {
        let core = FakeCore()
        core.kept = account()
        core.restored = Restored(account: account(), offline: true)
        let events = CoreEvents()
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        #expect(app.open(URL(fileURLWithPath: "/x/Inbox/Letter.docx")))
        #expect(app.handedOver != nil)
        events.signedOut()
        await observed { app.phase == .signedOut && app.files == nil }
        #expect(app.handedOver == nil)
        run.cancel()
    }

    /// The core's signed_out arriving while the check with Hearth at
    /// start is still out: the sign-out stands when the check answers
    /// with the session it was asked about (a busy machine left the app
    /// signed in, once in twenty runs).
    @Test(.timeLimit(.minutes(1))) func aSignOutDuringTheStartCheckStands() async {
        let core = FakeCore()
        core.kept = account()
        core.restored = Restored(account: account(), offline: false)
        let (entered, enter) = AsyncStream<Void>.makeStream()
        let (gate, open) = AsyncStream<Void>.makeStream()
        core.restoreHeld = {
            enter.yield()
            for await _ in gate { break }
        }
        let session = SessionModel(core: core)
        let restoring = Task { await session.restore() }
        for await _ in entered { break }
        #expect(session.handle(.signedOut))
        #expect(session.phase == .signedOut)
        open.yield()
        await restoring.value
        #expect(session.phase == .signedOut)
    }

    @Test func aFolderChangeReloadsThatFolderKeepingItsRows() async {
        let core = FakeCore()
        core.kept = account()
        core.rows["/"] = (0..<250).map { entry("/f\($0)") }
        core.restored = Restored(account: account(), offline: false)
        let events = CoreEvents()
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        let root = app.files!.root
        _ = root.entry(at: 220)
        core.rows["/"] = (0..<251).map { entry("/g\($0)") }
        events.folderChanged(path: "/")
        // Waits for the reload rather than a fixed time: the tests share
        // the main actor, and a busy moment must not fail this one.
        try? await until { root.count == 251 }
        let reads = core.pageReads
        #expect(root.entry(at: 220)?.name == "g220")
        #expect(core.pageReads == reads, "the pages on screen were read again with the reload")
        run.cancel()
    }
}

/// What the core keeps current while the app is in front: the folders
/// and Notes lists on screen, counted per view (a folder in two columns
/// stays watched until both leave).
@MainActor
struct LiveWatchTests {
    @Test func foldersOnScreenAreTheCoresToFollow() {
        let core = FakeCore()
        core.kept = account()
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        let files = app.files!
        files.folderShown("/")
        files.folderShown("/Docs")
        files.folderShown("/Docs")
        #expect(core.watched["app"] == ["/", "/Docs"])
        files.folderHidden("/Docs")
        #expect(core.watched["app"] == ["/", "/Docs"], "still in one column")
        files.folderHidden("/Docs")
        files.folderHidden("/")
        #expect(core.watched["app"] == nil, "nothing on screen")
        files.folderHidden("/")
        #expect(core.watched["app"] == nil)
    }

    @Test func notesListsOnScreenAreTheCoresToFollow() {
        let core = FakeCore()
        let notes = NotesModel(core: core)
        notes.listShown()
        notes.listShown()
        #expect(core.notesWatched)
        notes.listHidden()
        #expect(core.notesWatched, "the folders still show")
        notes.listHidden()
        #expect(!core.notesWatched)
    }
}

@MainActor
struct LinkOpeningTests {
    @Test func aLinkWaitsUntilOpened() {
        let app = AppModel(core: FakeCore(), events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        #expect(app.phase == .signedOut)
        #expect(!app.open(URL(string: "https://elsewhere.test/files")!) && app.route == nil)
        #expect(app.open(URL(string: "https://hearth.test/files/all/Docs")!))
        #expect(app.route == .folder("/Docs"))
        app.routeOpened()
        #expect(app.route == nil)
    }
}

@MainActor
struct MailedCodeTests {
    @Test func codeTypedAfterMailing() async {
        let core = FakeCore()
        core.codeAnswer = .success(.signedIn(account: account()))
        let done = Box<Account?>(nil)
        let m = SignInModel(core: core) { done.value = $0 }
        m.login = "ada"
        #expect(!m.canMailCode)
        m.login = "ada@example.test"
        await m.mailCode()
        #expect(m.stage == .emailCode(address: "ada@example.test"))
        m.code = "123456"
        #expect(m.canSubmitCode)
        await m.submitCode()
        #expect(core.calls == ["mail ada@example.test", "verify ada@example.test 123456"])
        #expect(done.value != nil)
    }

    @Test func aLinkFromAnotherDeviceAsksFirst() async {
        let core = FakeCore()
        core.codeAnswer = .success(.signedIn(account: account()))
        let done = Box<Account?>(nil)
        let m = SignInModel(core: core) { done.value = $0 }
        await m.openLink(URL(string: "https://hearth.test/app/signin/code#a=x&c=y&s=z")!)
        #expect(m.stage == .otherDevice(address: "ada@example.test", code: "111222") && done.value == nil)
        await m.signInHere()
        #expect(core.calls.last == "here ada@example.test 111222" && done.value != nil)
    }

    @Test func talkLinksGoToHearthTalkSignedInOrNot() {
        let app = AppModel(core: FakeCore(), events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        #expect(app.open(URL(string: "https://hearth.test/talk/r/1")!))
        // No web screen, no sign-in wait: the shell hands it to Hearth Talk.
        #expect(app.route == .talk("/talk/r/1") && app.webScreen == nil)
    }

    @Test func webScreensWaitForSignInAndPostTheirTicket() async throws {
        let core = FakeCore()
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        #expect(app.open(URL(string: "https://hearth.test/calendar/week")!))
        #expect(app.route == .webScreen("/calendar/week") && app.webScreen == nil)
        core.signInAnswer = .success(.signedIn(account: account()))
        app.signIn.login = "ada"
        app.signIn.password = "pw"
        await app.signIn.submitCredentials()
        try await until { app.webScreen != nil }
        let screen = try #require(app.webScreen)
        #expect(app.route == nil)
        #expect(screen.exchange.absoluteString == "https://hearth.test/api/v1/auth/web-ticket/exchange")
        #expect(String(decoding: screen.form, as: UTF8.self) == "ticket=wt%2B1&next=%2Fmail%3Fopen%3D1%3Aa%20b")
    }
}

@MainActor
struct SignInModelTests {
    @Test func passwordThenCode() async {
        let core = FakeCore()
        core.signInAnswer = .success(.secondFactor(methods: ["totp", "backup_code"]))
        core.codeAnswer = .success(.signedIn(account: account()))
        let done = Box<Account?>(nil)
        let m = SignInModel(core: core) { done.value = $0 }
        m.login = " ada "
        m.password = "pw"
        #expect(m.canSubmitCredentials)
        await m.submitCredentials()
        #expect(m.stage == .secondFactor(methods: [.totp, .backupCode]))
        #expect(m.method == .totp && !m.canSubmitCode)
        m.method = .backupCode
        m.code = "abc"
        await m.submitCode()
        #expect(core.calls == ["sign in ada", "code backupCode abc"])
        #expect(done.value?.username == "ada")
        #expect(m.password.isEmpty)
    }

    @Test func showsHearthsWords() async {
        let core = FakeCore()
        core.signInAnswer = .failure(.Refused(status: 401, code: "bad_credentials", message: "Wrong username or password"))
        let m = SignInModel(core: core) { _ in }
        m.login = "ada"
        m.password = "x"
        await m.submitCredentials()
        #expect(m.error == "Wrong username or password" && m.stage == .credentials && !m.busy)
    }

    @Test func cancelGoesBack() async {
        let core = FakeCore()
        core.signInAnswer = .success(.secondFactor(methods: ["passkey"]))
        let m = SignInModel(core: core) { _ in }
        m.login = "ada"
        m.password = "x"
        await m.submitCredentials()
        #expect(m.method == .passkey)
        m.cancel()
        #expect(m.stage == .credentials && m.password.isEmpty && core.calls.last == "cancel")
    }
}

@MainActor
struct FolderModelTests {
    @Test func offlineKeepsTheCache() async {
        let core = FakeCore()
        core.rows["/"] = [entry("/a")]
        core.refreshAnswer = .failure(.Offline)
        let f = FolderModel(core: core, path: "/", budgets: budgets())
        await f.refresh()
        #expect(f.status == .offline && f.count == 1)
    }

    @Test func emptyOnlyOnceListed() {
        let core = FakeCore()
        let f = FolderModel(core: core, path: "/New", budgets: budgets())
        #expect(!f.isEmpty && f.name == "New")
        core.rows["/New"] = []
        f.reload()
        #expect(f.isEmpty)
    }

    @Test func anEmptyFolderListedFirstShowsEmpty() async {
        let core = FakeCore()
        let f = FolderModel(core: core, path: "/Empty", budgets: budgets())
        #expect(!f.isEmpty)
        core.rows["/Empty"] = []
        core.refreshAnswer = .success(false)
        await f.refresh()
        #expect(f.isEmpty)
    }

    @Test func placesAreTheTopsFolders() {
        let core = FakeCore()
        core.rows["/"] = [entry("/A", dir: true), entry("/B", dir: true), entry("/c.txt")]
        let files = FilesModel(core: core, budgets: budgets())
        #expect(files.places.map(\.name) == ["A", "B"])
        #expect(files.folder("/") === files.root)
    }
}

@MainActor
struct LauncherAndSyncTests {
    @Test func appsNotNativeAreWebScreens() {
        let items = Launcher.items(for: account(apps: ["files", "mail"]))
        #expect(items.map(\.destination) == [.files, .web(path: "/mail")])
    }

    @Test func navigationHoldsNotesAndTheLibrary() {
        let a = account(apps: ["home", "files", "talk", "calendar", "mail", "notes"])
        // Notes and the Library, whatever the account's order; nothing else
        // (Mail is the phone's own app, Talk is Hearth Talk). The Library
        // comes with Files (Hearth lists no app for it).
        let places = Navigation.places(a)
        #expect(places.map(\.id) == ["notes", "reader"])
        #expect(places.last?.destination == .library)
        #expect(places.last?.name == "Library")
        // Notes and the Library are native: no web page to keep warm.
        #expect(places.first?.destination == .notes)
        #expect(Navigation.webPlaces(a).isEmpty)
        #expect(Navigation.places(account(apps: ["files", "notes"])).map(\.id) == ["notes", "reader"])
        #expect(Navigation.places(account(apps: ["calendar", "mail"])).isEmpty)
        #expect(Navigation.hasNotes(a))
        #expect(!Navigation.hasNotes(account(apps: ["files"])))
    }

    final class Browser: BrowserPresenter {
        var shown: [String] = []
        func present(_ url: URL) { shown.append(url.absoluteString) }
        func dismiss() { shown.append("dismissed") }
    }

    @Test func connectPollsUntilConnected() async {
        let core = FakeCore()
        core.polls = [.pending, .connected(deviceId: "d_1")]
        let m = SyncConnectModel(core: core, sleep: { _ in })
        #expect(m.state == .notConnected)
        let browser = Browser()
        m.connect(deviceName: "Phone", browser: browser)
        await m.finished()
        #expect(m.state == .connected(deviceID: "d_1"))
        #expect(browser.shown == ["https://hearth.test/connect/g1", "dismissed"])
    }

    @Test func deniedIsShown() async {
        let core = FakeCore()
        core.polls = [.denied]
        let m = SyncConnectModel(core: core, sleep: { _ in })
        m.connect(deviceName: "Phone", browser: Browser())
        await m.finished()
        #expect(m.state == .denied)
    }
}
