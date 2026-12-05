//
//  Copyright 2026 Readium Foundation. All rights reserved.
//  Use of this source code is governed by the BSD-style license
//  available in the top-level LICENSE file of the project.
//

import UIKit
import WebKit

/// Hearth: web views made before a book is opened, so a book's first
/// pages load in a web content process that is already running.
///
/// Each new `WKWebView` gets a web content process of its own, started
/// with its first load. On the iPhone simulator that was most of a book's
/// open (budgets run 19a0b52b, medians): from a spread's load to its HTML
/// being asked for, about 250 ms (the process starting), and from the HTML
/// served to the page committed, about 170 ms more, for each of the two
/// spreads the navigator loads (the page and the chapter ahead). A web view
/// made here loads a small page at once, which starts its process; a
/// spread made later takes it (`take()`) instead of making a new one.
///
/// The small page comes from the `readium` scheme, as a book's pages do
/// (`WebViewSchemeHandler.warmUpURL`), and not from `about:blank`: the
/// 170 ms belong to a process's first page from that scheme. Warmed with
/// an `about:blank` page the views asked for the HTML 15 ms after the
/// load but still committed 170 ms after it was served; warmed from the
/// scheme they commit 3 ms after (run 839479e7, the open's median 362 ms
/// against 221 ms). The book's page stays in the same process (measured:
/// the same process id).
///
/// The views are made the way `EPUBSpreadView` needs them (`WebView`: the
/// `readium` scheme handler, the media and writing tools settings), as a
/// configuration cannot be changed once the view exists; what is set per
/// spread (user scripts, message handlers, delegates, the publication's
/// server) is set when a spread takes one.
///
/// While they wait, the views are in the key window, full size, behind
/// everything else and clear, so their pages are laid out and drawn as a
/// spread's is: a page drawn once makes the first frames of the book's
/// page quicker (from its load to the first settle: 43 ms not in a
/// window, 16 ms drawn, run 12d95a3a). They take no touches and are hidden from
/// VoiceOver.
@MainActor enum EPUBWebViewPool {
    /// Web views whose warm-up page is loading or loaded, oldest first.
    private static var views: [WebView] = []

    /// The views whose warm-up page has loaded: only these are handed out,
    /// so a spread's navigation delegate never hears of that page.
    private static var warm: Set<ObjectIdentifier> = []

    /// Hears the warm-up pages' loads (`warm`) and drops a view whose load
    /// failed or whose process ended.
    private static let tracker = WarmUpTracker()

    /// Whether the memory warning observer is installed (once).
    private static var observesMemory = false

    /// Makes web views until `count` are waiting (made earlier ones count),
    /// in `window`.
    static func fill(count: Int, in window: UIWindow) {
        if !observesMemory {
            observesMemory = true
            NotificationCenter.default.addObserver(
                forName: UIApplication.didReceiveMemoryWarningNotification,
                object: nil, queue: .main
            ) { _ in
                Task { @MainActor in drain() }
            }
        }
        while views.count < count {
            let view = WebView(scheme: EPUBNavigatorViewModel.scheme)
            view.navigationDelegate = tracker
            park(view, in: window)
            view.load(URLRequest(url: WebViewSchemeHandler.warmUpURL))
            views.append(view)
        }
    }

    /// The oldest web view whose small page has loaded, taken out of the
    /// pool; nil when none has (the caller makes a new one).
    static func take() -> WebView? {
        guard let index = views.firstIndex(where: { warm.contains(ObjectIdentifier($0)) }) else {
            return nil
        }
        let view = views.remove(at: index)
        warm.remove(ObjectIdentifier(view))
        view.navigationDelegate = nil
        unpark(view)
        return view
    }

    /// Puts a waiting view at the back of `window`, full size and clear.
    private static func park(_ view: WebView, in window: UIWindow) {
        view.frame = window.bounds
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.isOpaque = false
        view.backgroundColor = .clear
        view.scrollView.backgroundColor = .clear
        view.isUserInteractionEnabled = false
        view.accessibilityElementsHidden = true
        window.insertSubview(view, at: 0)
    }

    /// Undoes `park`: the view as `WebView()` makes it, out of any window,
    /// for the spread that takes it.
    private static func unpark(_ view: WebView) {
        view.removeFromSuperview()
        view.autoresizingMask = []
        view.isOpaque = true
        view.isUserInteractionEnabled = true
        view.accessibilityElementsHidden = false
    }

    /// Lets every waiting view go, with its process (memory is short).
    static func drain() {
        views.forEach { $0.removeFromSuperview() }
        views.removeAll()
        warm.removeAll()
    }

    fileprivate static func loaded(_ webView: WKWebView) {
        guard views.contains(where: { $0 === webView }) else { return }
        warm.insert(ObjectIdentifier(webView))
    }

    fileprivate static func drop(_ webView: WKWebView) {
        webView.removeFromSuperview()
        views.removeAll { $0 === webView }
        warm.remove(ObjectIdentifier(webView))
    }
}

/// The navigation delegate of the views waiting in `EPUBWebViewPool`.
@MainActor private final class WarmUpTracker: NSObject, WKNavigationDelegate {
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        EPUBWebViewPool.loaded(webView)
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) {
        EPUBWebViewPool.drop(webView)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) {
        EPUBWebViewPool.drop(webView)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        EPUBWebViewPool.drop(webView)
    }
}
