// A minimal web view for Hearth's pages the app has no screen for yet (a
// public link's page, a web screen opened with its ticket). WebKit's own
// view, nothing added, in a sheet with Done.

import SwiftUI
import WebKit

#if os(iOS)
struct WebPage: UIViewRepresentable {
    let request: URLRequest

    func makeUIView(context: Context) -> WKWebView {
        let view = WKWebView()
        view.load(request)
        view.accessibilityIdentifier = "link.page"
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}
}
#else
struct WebPage: NSViewRepresentable {
    let request: URLRequest

    func makeNSView(context: Context) -> WKWebView {
        let view = WKWebView()
        view.load(request)
        view.setAccessibilityIdentifier("link.page")
        return view
    }

    func updateNSView(_ view: WKWebView, context: Context) {}
}
#endif

/// A web page in a sheet, closed with Done.
struct WebSheet: View {
    let request: URLRequest
    let done: () -> Void

    var body: some View {
        NavigationStack {
            WebPage(request: request)
                .ignoresSafeArea(edges: .bottom)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Done", action: done)
                            .accessibilityIdentifier("web.done")
                    }
                }
        }
        #if os(macOS)
        .frame(minWidth: 640, minHeight: 480)
        #endif
    }
}
