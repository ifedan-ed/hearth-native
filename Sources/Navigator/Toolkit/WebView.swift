//
//  Copyright 2026 Readium Foundation. All rights reserved.
//  Use of this source code is governed by the BSD-style license
//  available in the top-level LICENSE file of the project.
//

import Foundation
import WebKit

/// A custom web view which:
///  - Forwards copy: menu action to an EditingActionsController.
///  - Serves the `readium` scheme through a `WebViewSchemeHandler`, whose
///    server is set by the spread that shows it (Hearth: so the view can
///    be made before its publication is known, `EPUBWebViewPool`).
final class WebView: WKWebView {
    /// The navigator's editing actions, set by the spread that shows this
    /// view. Nil only while the view waits in `EPUBWebViewPool`, behind the
    /// window's content and taking no input.
    var editingActions: EditingActionsController?

    /// The configuration's handler of the `readium` scheme.
    let schemeHandler: WebViewSchemeHandler

    /// - Parameter scheme: The URL scheme the publication's server answers.
    init(scheme: String) {
        let schemeHandler = WebViewSchemeHandler()
        self.schemeHandler = schemeHandler

        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(schemeHandler, forURLScheme: scheme)
        config.mediaTypesRequiringUserActionForPlayback = .all

        // Disable the Apple Intelligence Writing tools in the web views.
        // See https://github.com/readium/swift-toolkit/issues/509#issuecomment-2577780749
        if #available(iOS 18.0, *) {
            config.writingToolsBehavior = .none
        }

        super.init(frame: .zero, configuration: config)

        #if DEBUG && swift(>=5.8)
            if #available(macOS 13.3, iOS 16.4, *) {
                isInspectable = true
            }
        #endif
    }

    /// Hands the view to a spread: the publication's server answers its
    /// `readium` requests, and the navigator's editing actions its menu.
    func attach(server: WebViewServer, editingActions: EditingActionsController) {
        schemeHandler.server = server
        self.editingActions = editingActions
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func clearSelection() {
        evaluateJavaScript("window.getSelection().removeAllRanges()")
    }

    override func buildMenu(with builder: any UIMenuBuilder) {
        editingActions?.buildMenu(with: builder)

        // Don't call super as it is the only way to remove the
        // "Copy Link with Highlight" menu item.
        // See https://github.com/readium/swift-toolkit/issues/509
//        super.buildMenu(with: builder)
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        super.canPerformAction(action, withSender: sender)
            && editingActions?.canPerformAction(action) == true
    }

    override func copy(_ sender: Any?) {
        Task {
            await editingActions?.copy()
        }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        setupDragAndDrop()
    }

    private func setupDragAndDrop() {
        if editingActions?.canCopy != true {
            guard
                let webScrollView = subviews.first(where: { $0 is UIScrollView }),
                let contentView = webScrollView.subviews.first(where: { $0.interactions.count > 1 }),
                let dragInteraction = contentView.interactions.first(where: { $0 is UIDragInteraction })
            else {
                return
            }
            contentView.removeInteraction(dragInteraction)
        }
    }
}

/// The `readium` scheme handler of a `WebView`: passes each request to the
/// server of the publication the view shows. A configuration's scheme
/// handler is fixed when the view is made, the publication only later.
/// Until then it answers one page alone, `warmUpURL`.
@MainActor final class WebViewSchemeHandler: NSObject, WKURLSchemeHandler {
    /// The publication's server; nil while the view waits in
    /// `EPUBWebViewPool`.
    var server: WebViewServer?

    /// The page `EPUBWebViewPool` loads to start a view's web content
    /// process. It is served from the book's own scheme, so the process
    /// has loaded a page from the scheme before the book's first one (the
    /// first such page cost about 170 ms before it committed, see
    /// `EPUBWebViewPool`), and WebKit keeps the book's page, in the same
    /// scheme, in the same process. No publication route is called
    /// `warm-up`: they are UUIDs and `assets`.
    static let warmUpURL = URL(string: "\(EPUBNavigatorViewModel.scheme)://warm-up/page.xhtml")!

    /// The warm-up page: XHTML as a book's pages, with some text, a style
    /// and a script, so the process's parser, layout and script engine
    /// have run once.
    private static let warmUpPage = Data("""
    <?xml version="1.0" encoding="UTF-8"?>
    <html xmlns="http://www.w3.org/1999/xhtml"><head><meta name="viewport" content="width=device-width"/>\
    <style>body{font:17px serif}</style></head><body><p>.</p>\
    <script>document.body.getBoundingClientRect()</script></body></html>
    """.utf8)

    func webView(_ webView: WKWebView, start urlSchemeTask: any WKURLSchemeTask) {
        if let server {
            server.webView(webView, start: urlSchemeTask)
            return
        }
        guard
            let url = urlSchemeTask.request.url, url == Self.warmUpURL,
            let response = HTTPURLResponse(
                url: url, statusCode: 200, httpVersion: "HTTP/1.1",
                headerFields: ["Content-Type": "application/xhtml+xml; charset=utf-8"]
            )
        else {
            urlSchemeTask.didFailWithError(URLError(.resourceUnavailable))
            return
        }
        urlSchemeTask.didReceive(response)
        urlSchemeTask.didReceive(Self.warmUpPage)
        urlSchemeTask.didFinish()
    }

    func webView(_ webView: WKWebView, stop urlSchemeTask: any WKURLSchemeTask) {
        server?.webView(webView, stop: urlSchemeTask)
    }
}
