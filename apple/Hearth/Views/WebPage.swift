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
final class WebPlace: NSObject, WKNavigationDelegate {
    @ObservationIgnored let view: WKWebView
    /// Its first page was asked for.
    private(set) var started = false
    /// A page is loading (the bar's thin progress line).
    private(set) var loading = false
    /// Some page has painted: until then the view stays hidden on the
    /// theme's ground (no white page before the first paint).
    private(set) var painted = false
    @ObservationIgnored private let host: String?

    init(host: String?) {
        self.host = host
        let config = WKWebViewConfiguration()
        #if os(iOS)
        config.applicationNameForUserAgent = "Mobile/15E148 HearthApp/\(Self.version)"
        #else
        config.applicationNameForUserAgent = "HearthApp/\(Self.version)"
        #endif
        view = WKWebView(frame: .zero, configuration: config)
        super.init()
        view.navigationDelegate = self
        view.allowsBackForwardNavigationGestures = true
        #if os(iOS)
        view.isOpaque = false
        view.backgroundColor = .clear
        view.scrollView.backgroundColor = .clear
        let refresh = UIRefreshControl()
        refresh.addAction(UIAction { [weak self] action in
            self?.view.reload()
            (action.sender as? UIRefreshControl)?.endRefreshing()
        }, for: .valueChanged)
        view.scrollView.refreshControl = refresh
        #endif
    }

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
    }

    func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
        painted = true
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        loading = false
        painted = true
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        loading = false
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        loading = false
    }

    /// Pages of this Hearth stay in the view; a link elsewhere opens in
    /// the browser.
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let host, action.targetFrame?.isMainFrame ?? true, let url = action.request.url,
              let to = url.host(), to.caseInsensitiveCompare(host) != .orderedSame, url.scheme?.hasPrefix("http") == true
        else { return .allow }
        #if os(iOS)
        await UIApplication.shared.open(url)
        #else
        NSWorkspace.shared.open(url)
        #endif
        return .cancel
    }
}

/// The session's web places, by key ("app.mail", "link./talk/r/42").
@MainActor
@Observable
final class WebPlaces {
    @ObservationIgnored private var places: [String: WebPlace] = [:]
    @ObservationIgnored let host: String?

    init(host: String?) {
        self.host = host
    }

    /// The place `key`, made on first use.
    func place(_ key: String) -> WebPlace {
        if let p = places[key] { return p }
        let p = WebPlace(host: host)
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

    /// Starts `key` at Hearth's `path` if it has not started: the core's
    /// one-time web ticket posted to its exchange, which signs the view in
    /// and lands on the page. Also used ahead of time for the main places.
    func open(_ key: String, path: String, core: any HearthProtocol) async throws {
        let p = place(key)
        guard !p.started else { return }
        let screen = try WebScreen(try await core.webTicket(next: path))
        p.start(screen.request)
    }

    /// Signed out: every place and the web session go.
    func forget() {
        places = [:]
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
    @Environment(\.colours) private var colours

    var body: some View {
        ZStack(alignment: .top) {
            Color(colours.page).ignoresSafeArea()
            WebPlaceView(place: place)
                .opacity(place.painted ? 1 : 0)
                .ignoresSafeArea(edges: .bottom)
            if place.loading {
                ProgressView().progressViewStyle(.linear).tint(Color(colours.accent)).frame(height: 2)
            }
        }
        .navigationTitle(title)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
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
                WebScreenView(place: place, title: title)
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
    let title: String
    let done: () -> Void
    @State private var place: WebPlace

    init(request: URLRequest, title: String, done: @escaping () -> Void) {
        self.request = request
        self.title = title
        self.done = done
        _place = State(initialValue: WebPlace(host: request.url?.host()))
    }

    var body: some View {
        NavigationStack {
            WebScreenView(place: place, title: title)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Done", action: done)
                            .accessibilityIdentifier("web.done")
                    }
                }
        }
        .onAppear { place.start(request) }
        #if os(macOS)
        .frame(minWidth: 640, minHeight: 480)
        #endif
    }
}
