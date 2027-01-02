// Hearth's web screens in the app's own frame (docs/design.md, "Web
// screens"): the areas not native yet (Mail, Calendar, the others) and
// public links. One WKWebView per place, kept for the session, so coming
// back to a place shows it as it was, at once. The view tells Hearth's
// page it is inside the app ("HearthApp/<version>" in its user agent):
// the page leaves out its own header and follows the device's theme, and
// the app's navigation bar stands in its place, so it never reads as a
// browser.

import HearthCore
import HearthKit
import SwiftUI
import WebKit
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// One web place: its view and what its screen draws from.
@MainActor
@Observable
final class WebPlace: NSObject, WKNavigationDelegate, WKUIDelegate, WKDownloadDelegate {
    @ObservationIgnored let view: WKWebView
    /// Its first page was asked for.
    private(set) var started = false
    /// A page is loading (the bar's thin progress line).
    private(set) var loading = false
    /// Some page has painted: until then the view stays hidden on the
    /// theme's ground (no white page before the first paint).
    private(set) var painted = false
    /// Connection lost between receiving a ticket and loading the page.
    private(set) var unreachable = false
    /// Files a page's Download brought, each waiting for the system's
    /// save panel (WebScreenView); then the system clears its folder.
    private(set) var downloaded: [URL] = []
    /// A download that failed, to be said once.
    var notDownloaded = false
    /// The downloads under way and where each goes.
    private var downloads: [WKDownload: URL?] = [:]
    var downloading: Bool { !downloads.isEmpty }
    /// The page's own title (WKWebView.title, observed): what the bar
    /// shows over a page that moves by itself (WebScreenView followsPage).
    private(set) var pageTitle: String?
    @ObservationIgnored private var titleWatch: NSKeyValueObservation?
    /// The page has somewhere to go back to (a book opened from Library,
    /// a mail from its list): the bar shows back (WebScreenView).
    private(set) var canGoBack = false
    /// Both Office and a public link can host the editor. A WebKit
    /// history gesture would bypass the check made by the bar's Back.
    private(set) var mayHaveOffice = false
    @ObservationIgnored private var urlWatch: NSKeyValueObservation?
    /// Hearth, by its origin: the pages this view keeps (nil: any).
    @ObservationIgnored private let hearth: LinkRouter?
    @ObservationIgnored private var backWatch: NSKeyValueObservation?
    /// How much of the view's foot the app covers, in points (CSS
    /// pixels): the tab bar and the home indicator. Hearth's page keeps
    /// its last content and its foot bars above it (--app-bottom-inset,
    /// web/src/lib/inApp.ts). Nil until the screen has measured it.
    @ObservationIgnored private var bottomInset: CGFloat?
    /// The keyboard is up: it covers the bar, and the page's own keyboard
    /// handling keeps its fields clear of it.
    @ObservationIgnored private var keyboardUp = false

    init(hearth: LinkRouter?) {
        self.hearth = hearth
        let config = WKWebViewConfiguration()
        #if HEARTH_TEST_SEAMS
        // A held save, then a refusal that also releases the cancelled
        // request, then a successful retry. Only the test's Office page.
        if ProcessInfo.processInfo.environment["HEARTH_TEST_OFFICE_CLOSE"] == "1" {
            config.userContentController.addUserScript(WKUserScript(source: """
                if (location.pathname.startsWith('/office/')) {
                    let release, calls = 0;
                    window.hearthOfficeClose = () => {
                        if (++calls === 1) return new Promise(resolve => { release = resolve })
                        if (calls === 2) { release(true); return Promise.resolve(false) }
                        return Promise.resolve(true)
                    }
                }
                """, injectionTime: .atDocumentEnd, forMainFrameOnly: true))
        }
        #endif
        #if os(iOS)
        config.applicationNameForUserAgent = "Mobile/15E148 HearthApp/\(Self.version)"
        #else
        config.applicationNameForUserAgent = "HearthApp/\(Self.version)"
        #endif
        view = WKWebView(frame: .zero, configuration: config)
        super.init()
        view.navigationDelegate = self
        view.uiDelegate = self
        view.allowsBackForwardNavigationGestures = true
        titleWatch = view.observe(\.title, options: [.new]) { [weak self] view, _ in
            let title = view.title
            Task { @MainActor in self?.pageTitle = title }
        }
        #if os(iOS)
        view.isOpaque = false
        view.backgroundColor = .clear
        view.scrollView.backgroundColor = .clear
        refresh.addAction(UIAction { [weak self] action in
            if let self, !self.mayHaveOffice { self.view.reload() }
            (action.sender as? UIRefreshControl)?.endRefreshing()
        }, for: .valueChanged)
        view.scrollView.refreshControl = refresh
        FormBar.hide(in: view)
        NotificationCenter.default.addObserver(self, selector: #selector(keyboard(_:)), name: UIResponder.keyboardWillShowNotification, object: nil)
        NotificationCenter.default.addObserver(self, selector: #selector(keyboard(_:)), name: UIResponder.keyboardWillHideNotification, object: nil)
        #endif
        urlWatch = view.observe(\.url, options: [.initial, .new]) { [weak self] view, _ in
            MainActor.assumeIsolated {
                let path = view.url?.path ?? ""
                let guarded = LinkRouter.mayHostOffice(path)
                self?.mayHaveOffice = guarded
                view.allowsBackForwardNavigationGestures = !guarded
                #if os(iOS)
                self?.officeShown(WebPlace.isOffice(path))
                #endif
            }
        }
        backWatch = view.observe(\.canGoBack, options: [.initial, .new]) { [weak self] view, _ in
            MainActor.assumeIsolated { self?.canGoBack = view.canGoBack }
        }
    }

    #if os(iOS)
    /// The view's own pull to refresh, kept to put back after an editor.
    @ObservationIgnored private let refresh = UIRefreshControl()

    /// An office document is (or is no longer) what the page shows. The
    /// editor draws and scrolls the document itself inside a frame that
    /// fills the page, so the view's outer scrolling has nothing to move:
    /// left on, a drag in the document also pulled the whole page (its
    /// bounce and pull to refresh), the page pinned its frame back to
    /// what was seen, and the document shook while it scrolled (Maintainer,
    /// 2026-12-06). Off for the editor; as it was for every other page.
    private func officeShown(_ shown: Bool) {
        let scroll = view.scrollView
        scroll.isScrollEnabled = !shown
        scroll.bounces = !shown
        // Keep ordinary public link scrolling, but a pull must not
        // reload the document currently open over the link.
        scroll.refreshControl = mayHaveOffice ? nil : refresh
        if shown { scroll.setContentOffset(.zero, animated: false) }
    }
    #endif

    /// Whether `path` is an office document's page (Hearth's /office/<id>).
    nonisolated static func isOffice(_ path: String) -> Bool { path.hasPrefix("/office/") }

    /// The page's title is no longer the one to show (the kept page,
    /// about to move to another file); the next title the page sets is.
    func forgetTitle() { pageTitle = nil }

    /// Sets the covered foot (the screen measures it) and tells the page
    /// when it changes.
    func setBottomInset(_ points: CGFloat) {
        let rounded = points.rounded(.up)
        guard rounded != bottomInset else { return }
        bottomInset = rounded
        applyInset()
    }

    /// Tells the page shown the covered foot (again after each new page):
    /// none while the keyboard is up.
    private func applyInset() {
        guard let bottomInset else { return }
        let px = keyboardUp ? 0 : Int(bottomInset)
        view.evaluateJavaScript("document.documentElement.style.setProperty('--app-bottom-inset','\(px)px')", completionHandler: nil)
    }

    #if os(iOS)
    @objc private func keyboard(_ note: Notification) {
        keyboardUp = note.name == UIResponder.keyboardWillShowNotification
        applyInset()
    }
    #endif

    /// Loads `request` once.
    func start(_ request: URLRequest) {
        guard !started else { return }
        started = true
        view.load(request)
    }

    static var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
    }

    // MARK: WKNavigationDelegate

    func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
        loading = true
        unreachable = false
    }

    func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
        // Every new page learns the bar's height before it is seen.
        applyInset()
        painted = true
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        loading = false
        painted = true
        finished?(true)
        finished = nil
    }

    /// Told once when the first page has loaded, or failed to (the web
    /// session's sign-in, WebPlaces.open).
    @ObservationIgnored var finished: ((Bool) -> Void)?

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        failed(error)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        failed(error)
    }

    private func failed(_ error: Error) {
        loading = false
        // Whatever kept the first page from coming (no network, a network's
        // own sign-in page in the way of the secure connection), an empty
        // screen says nothing. Cancelled is another page asked for.
        if !painted, let failure = error as? URLError, failure.code != .cancelled {
            unreachable = true
            // Its first page is still to come: Retry, or the next visit,
            // asks for it again.
            started = false
        }
        finished?(false)
        finished = nil
    }

    /// Pages of this Hearth stay in the view; a link elsewhere opens in
    /// the browser. Hearth is its origin (LinkRouter.holds): the same
    /// host over http or on another port is elsewhere, and never loads
    /// in the view that carries the session. A scheme that is neither a
    /// page's nor a person's address (WebLinks) is refused: the app never
    /// starts an installation (docs/decisions.md, "The stores update the
    /// apps").
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        if let url = action.request.url, !WebLinks.allows(url) { return .cancel }
        guard let hearth, action.targetFrame?.isMainFrame ?? true, let url = action.request.url,
              url.scheme == "http" || url.scheme == "https", !hearth.holds(url)
        else { return action.shouldPerformDownload ? .download : .allow }
        #if os(iOS)
        await UIApplication.shared.open(url)
        #else
        NSWorkspace.shared.open(url)
        #endif
        return .cancel
    }

    /// A file Hearth sends to be kept, not shown, is downloaded. Another
    /// site's (in a frame) is not.
    func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        let disposition = (response.response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Disposition")
        guard WebLinks.downloads(disposition: disposition, shown: response.canShowMIMEType) else { return .allow }
        guard let hearth, let url = response.response.url else { return .cancel }
        return hearth.holds(url) ? .download : .cancel
    }

    func webView(_ webView: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) { begin(download) }

    func webView(_ webView: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) { begin(download) }

    private func begin(_ download: WKDownload) {
        loading = false
        download.delegate = self
        downloads[download] = .some(nil)
    }

    // MARK: WKUIDelegate

    /// A link of Hearth's that asks for a window of its own opens in this
    /// view: the app has no other (a link elsewhere went to the browser
    /// above). Over an open document it is refused, as it would close it.
    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
                 windowFeatures: WKWindowFeatures) -> WKWebView? {
        if let url = action.request.url, let hearth, hearth.holds(url), !Self.isOffice(webView.url?.path ?? "") {
            webView.load(action.request)
        }
        return nil
    }

    // MARK: WKDownloadDelegate

    /// Into a folder of its own, under the name Hearth gives it. Hearth's
    /// refusal is no file.
    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse, suggestedFilename: String) async -> URL? {
        if let http = response as? HTTPURLResponse, http.statusCode >= 400 { fail(download); return nil }
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let file = dir.appendingPathComponent(FilesModel.stagedName(suggestedFilename))
        downloads[download] = file
        return file
    }

    func downloadDidFinish(_ download: WKDownload) {
        if let file = downloads.removeValue(forKey: download) ?? nil { downloaded.append(file) }
    }

    func download(_ download: WKDownload, didFailWithError error: any Error, resumeData: Data?) { fail(download) }

    /// Once: a refused one is told of its end again.
    private func fail(_ download: WKDownload) {
        guard let at = downloads.removeValue(forKey: download) else { return }
        if let at { try? FileManager.default.removeItem(at: at.deletingLastPathComponent()) }
        notDownloaded = true
    }

    /// The save panel over the first file has closed.
    func downloadShown() {
        if !downloaded.isEmpty { downloaded.removeFirst() }
    }
}

/// The session's web places, by key ("app.mail", "link./talk/r/42").
@MainActor
@Observable
final class WebPlaces {
    @ObservationIgnored private var places: [String: WebPlace] = [:]
    /// Hearth, by its origin: what every place keeps its pages to.
    @ObservationIgnored let hearth: LinkRouter?

    init(hearth: LinkRouter?) {
        self.hearth = hearth
    }

    /// The place `key`, made on first use.
    func place(_ key: String) -> WebPlace {
        if let p = places[key] { return p }
        let p = WebPlace(hearth: hearth)
        places[key] = p
        return p
    }

    /// Whether `key` has a view (loaded or loading).
    func has(_ key: String) -> Bool { places[key] != nil }

    /// Drops `key`'s view (the kept Office page, when memory is wanted).
    func drop(_ key: String) {
        places[key]?.view.removeFromSuperview()
        places[key] = nil
    }

    /// The web session's sign-in: nil before it, false while the first
    /// place's exchange runs, true once its page has loaded. The views
    /// share one cookie store, so that one exchange signs every view in;
    /// a second would end the first one's session on Hearth and leave the
    /// pages already loaded with a stale CSRF token (Talk's first open
    /// then failed).
    @ObservationIgnored private var signedIn: Bool?
    /// Hearth's origin, from the first exchange's address.
    @ObservationIgnored private var base: URL?

    /// Starts `key` at Hearth's `path` if it has not started. The first
    /// place posts the core's one-time web ticket to Hearth's exchange,
    /// which signs the views in and lands on the page; the others wait
    /// for that and load their page. Also used ahead of time for the main
    /// places.
    func open(_ key: String, path: String, core: any HearthProtocol) async throws {
        let p = place(key)
        guard !p.started else { return }
        if signedIn != nil {
            // Another place is signing in: its result, 20 s at most.
            for _ in 0..<200 where signedIn == false { try? await Task.sleep(for: .milliseconds(100)) }
            if signedIn == true, let base, let url = URL(string: path, relativeTo: base) {
                guard !p.started else { return }
                p.start(URLRequest(url: url))
                return
            }
        }
        signedIn = false
        do {
            let screen = try WebScreen(try await core.webTicket(next: path))
            guard !p.started else { signedIn = nil; return }
            base = URL(string: "/", relativeTo: screen.exchange)?.absoluteURL
            p.finished = { [weak self] ok in self?.signedIn = ok ? true : nil }
            p.start(screen.request)
        } catch {
            signedIn = nil
            throw error
        }
    }

    /// Shows Hearth's `path` in the place `key` (New note: Notes' new
    /// page): loaded in its view when the place has started, else as its
    /// first page.
    func go(_ key: String, path: String, core: any HearthProtocol) async throws {
        let p = place(key)
        if p.started, let base, let url = URL(string: path, relativeTo: base) {
            p.view.load(URLRequest(url: url))
        } else {
            try await open(key, path: path, core: core)
        }
    }

    /// Signed out: every place and the web session go.
    func forget() {
        places = [:]
        signedIn = nil
        base = nil
        WKWebsiteDataStore.default().removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) {}
    }
}

#if os(iOS)
/// A place's kept view in the layout.
struct WebPlaceView: UIViewRepresentable {
    let place: WebPlace

    func makeUIView(context: Context) -> WKWebView {
        place.view.removeFromSuperview()
        place.view.accessibilityIdentifier = "web.page"
        return place.view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}
}
#else
struct WebPlaceView: NSViewRepresentable {
    let place: WebPlace

    func makeNSView(context: Context) -> WKWebView {
        place.view.removeFromSuperview()
        place.view.setAccessibilityIdentifier("web.page")
        return place.view
    }

    func updateNSView(_ view: WKWebView, context: Context) {}
}
#endif

/// A web place as a screen: the page under the navigation bar on the
/// theme's ground, hidden until its first paint, a thin accent line
/// while a page loads. The bar (title, back) is the stack's.
struct WebScreenView: View {
    let place: WebPlace
    let title: String
    /// The bar follows the page's own title (a file's page that can move
    /// to another file by itself: the kept Office page, a web sheet);
    /// `title` until the page names something.
    var followsPage = false
    /// Only a sheet offers Done. History Back uses the same save check.
    var done: (() -> Void)? = nil
    /// Asks for the first page again when Hearth could not be reached.
    var retry: (() -> Void)? = nil
    @Environment(\.colours) private var colours
    @Environment(AppModel.self) private var app
    @State private var documentID = UUID()
    @State private var pending: Exit?
    @State private var warning: ExitWarning?

    /// The exact exit the person asked for. Ignore replies for a
    /// cancelled attempt or a different page in this web view.
    private struct Exit {
        let id = UUID()
        let url: URL?
        let throughHistory: Bool
    }

    /// Only an older editor without the bridge offers a manual exit.
    private struct ExitWarning {
        let request: Exit
        let older: Bool
    }

    private func finish(_ request: Exit) {
        guard place.view.url == request.url else { return }
        if request.throughHistory { place.view.goBack() }
        else { done?() }
    }

    /// A link asks for the sheet, and no other attempt is under way.
    private var leaving: Bool {
        app.leaveAsked && done != nil && pending == nil && warning == nil
    }

    /// The page waits for the editor, without navigating. WebKit's
    /// asynchronous call waits for the Promise, including a rejection.
    private func leave(throughHistory: Bool) {
        guard pending == nil else { return }
        let request = Exit(url: place.view.url, throughHistory: throughHistory)
        guard place.mayHaveOffice else { finish(request); return }
        pending = request
        place.view.callAsyncJavaScript("""
            if (typeof window.hearthOfficeClose === 'undefined')
                return document.querySelector('.office-stage') ? 'older' : 'safe'
            return (await window.hearthOfficeClose()) === true ? 'safe' : 'stay'
            """, arguments: [:], in: nil, in: .page) { result in
            guard pending?.id == request.id else { return }
            pending = nil
            guard place.view.url == request.url else { return }
            let reply = (try? result.get()) as? String
            if reply == "safe" { finish(request) }
            else { warning = ExitWarning(request: request, older: reply == "older") }
        }
    }

    var body: some View {
        ZStack(alignment: .top) {
            Color(colours.page).ignoresSafeArea()
            WebPlaceView(place: place)
                .opacity(place.painted ? 1 : 0)
                .allowsHitTesting(pending == nil)
                .ignoresSafeArea(edges: .bottom)
            if place.unreachable {
                ContentUnavailableView {
                    Label { Text("Cannot reach Hearth") } icon: { HearthIcon(name: "ic_offline", size: 48) }
                } actions: {
                    if let retry {
                        Button("Retry", action: retry).accessibilityIdentifier("web.retry")
                    }
                }
            }
            if place.loading || place.downloading || pending != nil {
                ProgressView().progressViewStyle(.linear).tint(Color(colours.accent)).frame(height: 2)
            }
        }
        // The page runs under the tab bar to the screen's foot; the safe
        // area's foot (the tab bar and the home indicator, the keyboard
        // left out) is what it must keep clear of.
        .background {
            GeometryReader { g in
                Color.clear
                    .onAppear { place.setBottomInset(g.safeAreaInsets.bottom) }
                    .onChange(of: g.safeAreaInsets.bottom) { _, b in place.setBottomInset(b) }
            }
            .ignoresSafeArea(.keyboard)
        }
        .navigationTitle(followsPage ? PageTitle.shown(place.pageTitle) ?? title : title)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .interactiveDismissDisabled(place.mayHaveOffice)
        .onChange(of: place.mayHaveOffice, initial: true) {
            app.webDocument(documentID, active: place.mayHaveOffice)
        }
        .onAppear { if done != nil { app.screenOver(documentID, active: true) } }
        // A link waiting closes the sheet as Done does, once an attempt
        // under way has ended.
        .onChange(of: leaving, initial: true) {
            guard leaving else { return }
            app.leaveTaken()
            leave(throughHistory: false)
        }
        .onDisappear {
            pending = nil
            warning = nil
            app.webDocument(documentID, active: false)
            app.screenOver(documentID, active: false)
        }
        .task(id: pending?.id) {
            guard let request = pending else { return }
            // The page times out first. Keep an unresponsive web process
            // from leaving the native bar stuck in Saving.
            do { try await Task.sleep(for: .seconds(17)) } catch { return }
            guard pending?.id == request.id else { return }
            pending = nil
            warning = ExitWarning(request: request, older: false)
        }
        .fileMover(isPresented: Binding(get: { !place.downloaded.isEmpty }, set: { if !$0 { place.downloadShown() } }),
                   file: place.downloaded.first) { result in
            if case .failure = result { place.notDownloaded = true }
        }
        .alert("Not downloaded", isPresented: Binding(get: { place.notDownloaded }, set: { place.notDownloaded = $0 })) {
            Button("OK") {}
        }
        .alert("Save not confirmed", isPresented: Binding(
            get: { warning != nil }, set: { if !$0 { warning = nil } }
        ), presenting: warning) { issue in
            if issue.older {
                Button("Leave", role: .destructive) { finish(issue.request) }
            } else {
                Button("Retry") {
                    if issue.request.url == place.view.url { leave(throughHistory: issue.request.throughHistory) }
                }
                .accessibilityIdentifier("office.close.retry")
            }
            Button("Cancel", role: .cancel) {}
        } message: { issue in
            if issue.older { Text("This version of Hearth cannot confirm the save. Save in Office before leaving.") }
            else { Text("Your document is still open. Check your connection and try again.") }
        }
        .toolbar {
            if pending != nil {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { pending = nil }
                        .accessibilityIdentifier("office.close.cancel")
                }
            } else if done != nil {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { leave(throughHistory: false) }
                        .accessibilityIdentifier("web.done")
                }
            }
            if place.canGoBack && pending == nil {
                ToolbarItem(placement: .navigation) {
                    Button {
                        leave(throughHistory: true)
                    } label: {
                        Label { Text("Back") } icon: { Image(systemName: "chevron.backward") }
                    }
                    .accessibilityIdentifier("web.back")
                }
            }
        }
    }
}

/// An app's web place, started with its ticket when first shown.
struct AppWebScreen: View {
    let key: String
    let path: String
    let title: String
    let places: WebPlaces
    @Environment(AppModel.self) private var app
    @State private var problem: String?

    var body: some View {
        let place = places.place(key)
        Group {
            if let problem {
                ContentUnavailableView {
                    Label { Text(problem) } icon: { HearthIcon(name: "ic_offline", size: 48) }
                } actions: {
                    Button("Retry") { self.problem = nil; Task { await start() } }
                        .accessibilityIdentifier("web.retry")
                }
                .navigationTitle(title)
            } else {
                WebScreenView(place: place, title: title, retry: { Task { await start() } })
            }
        }
        .task(id: key) { await start() }
    }

    private func start() async {
        do {
            try await places.open(key, path: path, core: app.core)
        } catch {
            problem = CoreErrors.message(error)
        }
    }
}

/// A Hearth page from a link (a public link, a web screen opened from
/// outside), in a sheet with Done, in the app's frame as the places are.
struct WebSheet: View {
    let request: URLRequest
    /// The request again after Hearth could not be reached: a screen's
    /// takes a new ticket, as one is good for a minute and for one use.
    let again: () async throws -> URLRequest
    let title: String
    let done: () -> Void
    @State private var place: WebPlace

    init(request: URLRequest, title: String, again: @escaping () async throws -> URLRequest, done: @escaping () -> Void) {
        self.request = request
        self.again = again
        self.title = title
        self.done = done
        _place = State(initialValue: WebPlace(hearth: request.url.map { LinkRouter(origin: $0) }))
    }

    var body: some View {
        NavigationStack {
            WebScreenView(place: place, title: title, followsPage: true, done: done, retry: retry)
        }
        .onAppear { place.start(request) }
        #if os(macOS)
        .frame(minWidth: 640, minHeight: 480)
        #endif
    }

    /// No ticket either: the screen stays as it is, with Retry.
    private func retry() {
        Task { if let request = try? await again() { place.start(request) } }
    }
}

#if os(iOS)
/// iOS's bar over the keyboard in a web page's fields (previous, next,
/// Done): Hearth's pages have their own send and close, and the bar only
/// took room above Talk's composer. The page's content view (WebKit's
/// WKContentView, which answers inputAccessoryView) is given a subclass of
/// its own class, made once, that answers nil; the view is otherwise
/// untouched. A WebKit without that view keeps its bar.
@MainActor
enum FormBar {
    static func hide(in webView: WKWebView) {
        guard let content = webView.scrollView.subviews.first(where: { NSStringFromClass(type(of: $0)).hasPrefix("WKContent") }) else {
            return
        }
        let base: AnyClass = type(of: content)
        let name = "HearthNoFormBar_" + NSStringFromClass(base)
        if let made = NSClassFromString(name) ?? makeClass(name, base: base) {
            object_setClass(content, made)
        }
    }

    private static func makeClass(_ name: String, base: AnyClass) -> AnyClass? {
        guard let made = objc_allocateClassPair(base, name, 0),
              let method = class_getInstanceMethod(UIResponder.self, #selector(getter: UIResponder.inputAccessoryView)) else {
            return nil
        }
        let none: @convention(block) (AnyObject) -> UIView? = { _ in nil }
        class_addMethod(made, #selector(getter: UIResponder.inputAccessoryView), imp_implementationWithBlock(none),
                        method_getTypeEncoding(method))
        objc_registerClassPair(made)
        return made
    }
}
#endif
