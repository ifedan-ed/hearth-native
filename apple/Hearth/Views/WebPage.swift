// A minimal web view for Hearth's pages the app has no screen for yet (a
// public link's page). WebKit's own view, nothing added.

import SwiftUI
import WebKit

#if os(iOS)
struct WebPage: UIViewRepresentable {
    let url: URL

    func makeUIView(context: Context) -> WKWebView {
        let view = WKWebView()
        view.load(URLRequest(url: url))
        view.accessibilityIdentifier = "link.page"
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}
}
#else
struct WebPage: NSViewRepresentable {
    let url: URL

    func makeNSView(context: Context) -> WKWebView {
        let view = WKWebView()
        view.load(URLRequest(url: url))
        view.setAccessibilityIdentifier("link.page")
        return view
    }

    func updateNSView(_ view: WKWebView, context: Context) {}
}
#endif
