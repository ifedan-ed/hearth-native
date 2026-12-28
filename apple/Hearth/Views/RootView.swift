// Signed out or signed in; the account's accent over everything.

import HearthCore
import HearthKit
import SwiftUI
#if os(iOS) && HEARTH_TEST_SEAMS
import notify
#endif

struct RootView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.openURL) private var openURL
    /// Hearth Talk asked for a sign-in (AppHandoff): its request's nonce,
    /// while the confirm sheet shows.
    @State private var handoffNonce: String?

    var body: some View {
        let colours = HearthColours(primary: app.account?.primary ?? "")
        Group {
            switch app.phase {
            case .signedOut: SignInView(model: app.signIn, origin: app.links.origin, title: "Hearth", offersPasskeys: true, handoff: nil)
            case .signedIn(let account): SignedInView(account: account, hearth: app.links)
            }
        }
        .tint(Color(colours.accent))
        .environment(\.colours, colours)
        .overlay(alignment: .bottom) {
            if app.updateRequired {
                Label("Update Hearth", systemImage: "arrow.down.app")
                    .padding(12)
                    .background(.bar, in: Capsule())
                    .padding()
            } else if let notice = app.notice {
                Text(notice)
                    .padding(12)
                    .background(.bar, in: Capsule())
                    .padding()
                    .accessibilityIdentifier("notice")
                    .task {
                        try? await Task.sleep(for: .seconds(4))
                        app.noticeSeen()
                    }
            }
        }
        // Universal links (https on Hearth's host) and the app's scheme
        // both arrive here (SwiftUI hands universal links to onOpenURL).
        // A link of Hearth's the app has no place for (/mail: the phone's
        // own Mail app and the web keep Mail) goes on to the browser.
        .onOpenURL { url in
            // Hearth Talk asks to be signed in (signed in here only).
            if url.scheme == AppHandoff.hearthScheme, url.path == "/handoff" {
                if app.account != nil { handoffNonce = AppHandoff.requestNonce(in: url) }
                return
            }
            if !app.open(HandedOver.readable(url)), url.scheme == "https" { openURL(url) }
        }
        .task { if let link = LaunchSettings.testLink { app.open(link) } }
        .task(id: app.pdf?.id) {
            guard app.pdf != nil, let link = LaunchSettings.testLinkOverPdf else { return }
            // Long enough for a busy Mac's test to see the PDF first.
            try? await Task.sleep(for: .seconds(15))
            if !Task.isCancelled { app.open(link) }
        }
        .confirmationDialog("Sign in to Hearth Talk as \(app.account?.displayName ?? "")", isPresented: handoffAsked,
                            titleVisibility: .visible, presenting: handoffNonce) { nonce in
            Button("Allow") { Task { await handOff(nonce: nonce) } }
                .accessibilityIdentifier("handoff.allow")
            Button("Cancel", role: .cancel) {}
                .accessibilityIdentifier("handoff.cancel")
        }
        // A result of the system's search: a note opens in Notes, a file
        // or folder through its link (SystemSearchResults).
        .modifier(SystemSearchResults())
        // A file opened in Office, the PDF app or the reader (or a Hearth
        // page from a link) covers the screen on iPhone and iPad, under the
        // app's bar with the file's name; on the Mac, a sheet.
        #if os(iOS)
        .fullScreenCover(item: webScreen) { screen in
            WebSheet(request: screen.request, title: screen.title ?? webTitle(screen.next)) { app.webScreenClosed() }
        }
        #else
        .sheet(item: webScreen) { screen in
            WebSheet(request: screen.request, title: screen.title ?? webTitle(screen.next)) { app.webScreenClosed() }
        }
        #endif
        // A document another app handed over: its folder, then Office.
        .sheet(item: handedOver) { model in
            if let files = app.files {
                OfficeImportSheet(model: model, files: files) { app.handedOver = nil }
            }
        }
        // A PDF on the PDF screen: full screen on iPhone and iPad, a large
        // sheet on the Mac.
        #if os(iOS)
        .fullScreenCover(item: pdfScreen) { PdfScreen(model: $0) }
        #else
        // The sheet starts below this window's toolbar. Keep its bottom
        // edge and the controls for annotations, forms and signing in view.
        .background {
            GeometryReader { window in
                let insets = window.safeAreaInsets
                let width = window.size.width - insets.leading - insets.trailing
                let height = window.size.height - insets.top - insets.bottom
                Color.clear.sheet(item: pdfScreen) { model in
                    PdfScreen(model: model)
                        .frame(width: min(900, max(0, width - 32)), height: min(640, max(0, height - 32)))
                        .presentationSizing(.fitted)
                }
            }
        }
        #endif
        .sheet(item: publicLink) { link in
            WebSheet(request: URLRequest(url: link.url), title: "Shared link") { app.routeOpened() }
        }
        // Talk is Hearth Talk's: a Talk link opens that app, or offers it.
        .modifier(TalkHandoff())
        .onAppear { app.budgets.step("root") }
        .task { await app.run() }
    }

    /// The confirm sheet shows while a request waits.
    private var handoffAsked: Binding<Bool> {
        Binding(get: { handoffNonce != nil }, set: { if !$0 { handoffNonce = nil } })
    }

    /// Allowed: a one-time code from Hearth, left with the request's nonce
    /// where only Hearth Talk reads it (HandoffBox); then Talk is opened,
    /// by a link that carries nothing.
    private func handOff(nonce: String) async {
        do {
            let answer = try await AppHandoff.allow(core: app.core, server: app.links.origin.absoluteString, nonce: nonce)
            if HandoffBox.put(answer) { openURL(AppHandoff.returned) }
        } catch {
            app.failed(error)
        }
    }
}

extension RootView {
    /// A public link to show; closing the sheet ends the route.
    private var publicLink: Binding<PublicLink?> {
        Binding(
            get: { if case .publicLink(let url) = app.route { PublicLink(url: url) } else { nil } },
            set: { if $0 == nil { app.routeOpened() } })
    }
}

extension RootView {
    /// A web screen's title: the name of the app whose path `next` is in,
    /// else the instance's name.
    private func webTitle(_ next: String) -> String {
        let path = next.split(separator: "?").first.map(String.init) ?? next
        let apps = app.account?.apps ?? []
        return apps.first { path == $0.path || path.hasPrefix($0.path + "/") }?.name ?? app.account?.instanceName ?? "Hearth"
    }

    /// A document handed over by another app; closing the sheet drops it.
    private var handedOver: Binding<OfficeImport?> {
        Binding(get: { app.handedOver }, set: { if $0 == nil { app.handedOver = nil } })
    }

    /// The PDF open; closing the screen saves and ends it.
    private var pdfScreen: Binding<PdfModel?> {
        Binding(get: { app.pdf }, set: { if $0 == nil { app.closePdf() } })
    }

    /// The web screen open; closing the sheet ends it.
    private var webScreen: Binding<WebScreen?> {
        Binding(get: { app.webScreen }, set: { if $0 == nil { app.webScreenClosed() } })
    }
}

extension WebScreen {
    /// The ticket's form, posted to its exchange (which redirects to the
    /// screen, signed in).
    var request: URLRequest {
        var r = URLRequest(url: exchange)
        r.httpMethod = "POST"
        r.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        r.httpBody = form
        return r
    }
}

/// A public link's page, as a sheet's item.
struct PublicLink: Identifiable {
    let url: URL
    var id: URL { url }
}

/// Phones: tabs. iPad (full width) and Mac: a sidebar. The session's web
/// places live as long as it does.
struct SignedInView: View {
    let account: Account
    @State private var places: WebPlaces
    /// The page kept for opening office documents (KeptOffice).
    @State private var kept: KeptOffice?
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    @State private var offerShown = false
    /// Where the person is, for both frames: a foldable iPhone opened or
    /// closed (an iPad window made narrow) goes on where it was.
    @State private var place = ShellPlace(
        phone: PhonePlace(tab: LaunchSettings.testLibrary != nil ? .app(Navigation.library)
            : LaunchSettings.testOpenPath == nil ? .home : .files),
        wide: WidePlace(selection: LaunchSettings.testLibrary != nil ? .app(Navigation.library)
            : LaunchSettings.testOpenPath == nil ? .home : .place(.myFiles)))
    /// The sheets and viewers open over either frame.
    @State private var presenter = Presenter()
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var sizeClass
    #if HEARTH_TEST_SEAMS
    /// The width a UI test asked for (TestTurn).
    @State private var testWide: Bool?
    #endif
    #endif

    /// `hearth`: Hearth's address (the web places keep their pages to it).
    init(account: Account, hearth: LinkRouter) {
        self.account = account
        _places = State(initialValue: WebPlaces(hearth: hearth))
    }

    var body: some View {
        framed
            .modifier(SettingsSheet(shown: settingsShown, account: account))
            .modifier(CopilotPresentation())
            // Once per account, after sign-in: Contacts and Calendar.
            .task(id: account.userId) {
                // Test builds: a document handed over once signed in.
                if let doc = LaunchSettings.testHandedOver { app.open(doc) }
                guard let setup = app.contactsSetup else { return }
                if LaunchSettings.testSkipsOffers { setup.offerSeen() }
                offerShown = setup.offerDue
            }
            .sheet(isPresented: $offerShown) {
                if let setup = app.contactsSetup { ContactsOfferSheet(setup: setup) }
            }
            // The kept Office page: made once the app has settled. Office,
            // the PDF app and the reader open from Files, so it comes with
            // Files (Hearth lists none of them as apps).
            .task {
                let k = KeptOffice(places: places, core: app.core)
                kept = k
                KeptOffice.current = k
                try? await Task.sleep(for: .seconds(3))
                if account.apps.contains(where: { $0.id == "files" }) { await k.warm() }
            }
            #if os(iOS)
            .fullScreenCover(item: keptOpen) { open in
                if let kept { KeptSheet(kept: kept, open: open) }
            }
            // A book in the app's reader (from the Library or Files).
            .fullScreenCover(item: reading) { request in
                ReaderScreen(request: request, core: app.core, budgets: app.budgets) { app.readerClosed() }
                    .environment(app)
                    .environment(\.colours, colours)
            }
            .modifier(StepsAside(shown: app.reading != nil) { app.readerClosed() })
            #else
            .sheet(item: keptOpen) { open in
                if let kept { KeptSheet(kept: kept, open: open) }
            }
            #endif
            // A link to a book (/reader/<id>): the reader, through the
            // one place that decides where books open (BookOpener).
            .onChange(of: app.route, initial: true) {
                guard case .book(let id) = app.route else { return }
                app.routeOpened()
                Task { await BookOpener.openLink(fileId: id, app: app) }
            }
            // A note asked for by a shortcut, the widget or the system's
            // search, once nothing covers the app: to Notes.
            .onChange(of: app.route, initial: true) {
                switch app.route {
                case .newNote(let quick)?:
                    app.routeOpened()
                    NoteRequests.shared.ask(quick ? .quick : .new)
                case .note(let id)?:
                    app.routeOpened()
                    NoteRequests.shared.ask(.open(id))
                default: break
                }
            }
            // A file's link by number (/files/id/<id>): where it is now.
            .onChange(of: app.route, initial: true) {
                guard case .item(let id) = app.route else { return }
                app.routeOpened()
                Task { await app.openItem(id) }
            }
            // Signed out: the web session goes with the app's.
            .onDisappear {
                kept?.stop()
                places.forget()
            }
    }

    /// The frame with what opens over it, held above the two frames: a
    /// sheet, the camera or a file open stays as the one gives way to the
    /// other.
    @ViewBuilder private var framed: some View {
        if let files = app.files {
            // The sheets' contents see the presenter too: it is set outside
            // the modifier that presents them.
            shell
                .modifier(ItemPresentations(files: files, presenter: presenter))
                .environment(presenter)
        } else {
            shell
        }
    }

    /// The frame drawn: the one the place was last turned to.
    @ViewBuilder private var shell: some View {
        #if os(iOS)
        Group {
            if place.isWide ?? wideNow {
                SplitShell(account: account, places: places, at: $place.wide, presenter: presenter)
            } else {
                PhoneShell(account: account, places: places, at: $place.phone, presenter: presenter)
            }
        }
        .onChange(of: wideNow, initial: true) { turn() }
        #if HEARTH_TEST_SEAMS
        .task {
            guard LaunchSettings.testTurns else { return }
            for await _ in TestTurn.signals() { testWide = !wideNow }
        }
        #endif
        #else
        SplitShell(account: account, places: places, at: $place.wide, presenter: presenter)
        #endif
    }

    /// Settings' sheet, in the frame drawn.
    private var settingsShown: Binding<Bool> {
        #if os(iOS)
        (place.isWide ?? wideNow) ? $place.wide.settings : $place.phone.settings
        #else
        $place.wide.settings
        #endif
    }

    #if os(iOS)
    /// Whether the screen has room for the sidebar.
    private var wideNow: Bool {
        #if HEARTH_TEST_SEAMS
        if let testWide { return testWide }
        #endif
        return sizeClass != .compact
    }

    /// The width changed: the note and the lists are held over, then the
    /// other frame drawn at the same place.
    private func turn() {
        if place.isWide != nil {
            FrameTurn.shared.begin()
        }
        place.turn(wide: wideNow)
    }
    #endif
}

/// Settings over the app (the account's button; on the Mac its own window
/// too).
private struct SettingsSheet: ViewModifier {
    @Binding var shown: Bool
    let account: Account
    @Environment(AppModel.self) private var app

    func body(content: Content) -> some View {
        content.sheet(isPresented: $shown) {
            NavigationStack { SettingsView(account: account, core: app.core) }
            #if os(macOS)
                .frame(minWidth: 420, minHeight: 360)
            #endif
        }
    }
}

#if os(iOS) && HEARTH_TEST_SEAMS
/// Test builds (HEARTH_TEST_TURNS=1): the UI test's signal, at which the
/// app takes the other width, as a foldable iPhone opened or closed does
/// (no simulator lets a UI test do that). A Darwin notification: it
/// arrives whatever lies over the app.
enum TestTurn {
    static let name = "com.danvics.hearth.test.turn"

    static func signals() -> AsyncStream<Void> {
        AsyncStream { more in
            var token: Int32 = 0
            notify_register_dispatch(name, &token, .main) { _ in more.yield() }
            let kept = token
            more.onTermination = { _ in notify_cancel(kept) }
        }
    }
}
#endif

extension SignedInView {
    /// The book open in the reader; closing the cover closes it.
    private var reading: Binding<BookRequest?> {
        Binding(get: { app.reading }, set: { if $0 == nil { app.readerClosed() } })
    }

    /// The open shown in the kept Office page; closing the cover closes it.
    private var keptOpen: Binding<KeptOpen?> {
        Binding(get: { kept?.showing }, set: { if $0 == nil { kept?.close() } })
    }
}

/// A Talk link (LinkRoute.talk) handed to Hearth Talk, an app of its own
/// (Maintainer, 2026-12-03: no Talk inside Hearth): opened at the chat through
/// its "hearthtalk:" scheme; when the system has no app for it, a small
/// sheet with the same place on the web.
struct TalkHandoff: ViewModifier {
    @Environment(AppModel.self) private var app
    @State private var offer = false
    /// The place on the web, for the sheet.
    @State private var page: URL?

    func body(content: Content) -> some View {
        content
            .onChange(of: app.route, initial: true) {
                guard case .talk(let path) = app.route else { return }
                app.routeOpened()
                guard let url = LinkRouter.talkAppURL(path) else { return }
                page = app.links.talkOnTheWeb(path)
                // SystemLinks answers on the main actor. OpenURLAction's
                // completion came on another thread on the Mac, and setting
                // the sheet's state there crashed the app (testLinks).
                Task { @MainActor in
                    if !(await SystemLinks.open(url)) { offer = true }
                }
            }
            .sheet(isPresented: $offer) {
                NoTalkSheet(page: page) { offer = false }
                    .presentationDetents([.medium])
            }
    }
}

/// Hearth Talk is not installed: its name, and Open in browser or Not now.
/// Never a page that hands out apps: the App Store does that.
struct NoTalkSheet: View {
    let page: URL?
    let done: () -> Void
    @Environment(\.openURL) private var openURL
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(spacing: 16) {
            HearthIcon(name: "ic_app_talk", size: 48).foregroundStyle(Color(colours.accent))
            Text("Hearth Talk").font(.title2.weight(.semibold))
            ProminentButton(title: "Open in browser", id: "talk.browser") {
                if let page { openURL(page) }
                done()
            }
            Button("Not now", action: done).accessibilityIdentifier("talk.notnow")
        }
        .padding(24)
        .frame(maxWidth: 420)
        // A container, so its buttons keep their own identifiers.
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("talk.sheet")
    }
}
