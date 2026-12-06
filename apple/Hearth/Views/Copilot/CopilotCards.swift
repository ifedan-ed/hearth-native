// A turn's results as cards (a figure, a page, a file, a presentation,
// report or infographic) and its proposals. A page is the HTML string
// Hearth sent, in a web view of its own: scripts on, no network, no
// session, nothing kept.

import HearthCore
import HearthKit
import SwiftUI
import WebKit

/// Hearth's link to a place in Files, which the app opens natively.
func filesLink(_ path: String) -> String {
    "/files/all" + path.split(separator: "/", omittingEmptySubsequences: false).map {
        String($0).addingPercentEncoding(withAllowedCharacters: .urlPathAllowed.subtracting(CharacterSet(charactersIn: "/"))) ?? String($0)
    }.joined(separator: "/")
}

struct ResultCardView: View {
    let card: CopilotCard
    let model: CopilotModel
    let link: (String) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            switch card.kind {
            case .picture: PictureBody(card: card, model: model)
            case .page: PageBody(card: card, model: model)
            case .file: head(card.title, [card.detail, card.path].filter { !$0.isEmpty }.joined(separator: " · "))
            case .made: MadeBody(card: card, model: model)
            }
            if !card.path.isEmpty {
                Button("Show in Files") { link(filesLink(card.path)) }
                    .buttonStyle(.borderedProminent)
                    .accessibilityIdentifier("copilot.showInFiles")
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 20))
        // A container: on the plain stack the card's identifier replaced
        // its children's own, so Open and Show in Files were both
        // "copilot.card.page" and "copilot.page.open" and
        // "copilot.showInFiles" could not be found.
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("copilot.card.\(card.kind)")
    }

    private func head(_ title: String, _ line: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.headline).lineLimit(2)
            if !line.isEmpty { Text(line).font(.subheadline).foregroundStyle(Color(colours.muted)) }
        }
    }
}

/// A figure (its light or dark version for the appearance) or a picture.
private struct PictureBody: View {
    let card: CopilotCard
    let model: CopilotModel
    @Environment(\.colorScheme) private var scheme
    @State private var path: String?

    var body: some View {
        let ratio = card.width > 0 && card.height > 0 ? CGFloat(card.width) / CGFloat(card.height) : 4 / 3
        Group {
            if let path, let image = PlatformImage(contentsOfFile: path) {
                picture(image).resizable().scaledToFit()
            } else {
                Color.clear
            }
        }
        .aspectRatio(ratio, contentMode: .fit)
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .accessibilityLabel(card.title)
        .task(id: scheme) { path = await model.picture(card.key, dark: scheme == .dark && card.figure) }
        if !card.figure { Text(card.title).font(.subheadline) }
    }
}

/// A picture of the platform's kind as SwiftUI's.
private func picture(_ image: PlatformImage) -> Image {
    #if os(iOS)
    Image(uiImage: image)
    #else
    Image(nsImage: image)
    #endif
}

/// A page made: working in an isolated web view, Open and Download.
private struct PageBody: View {
    let card: CopilotCard
    let model: CopilotModel
    @State private var html: String?
    @State private var open = false

    var body: some View {
        Text(card.title).font(.headline)
        Group {
            if let html { IsolatedPage(html: html) } else { Color.clear }
        }
        .frame(height: 320)
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .task(id: card.key) { html = await model.page(card.key) }
        HStack {
            Button { open = true } label: { Label { Text("Open") } icon: { Image("ic_open") } }
                .disabled(html == nil)
                .accessibilityIdentifier("copilot.page.open")
            if let html {
                ShareLink(item: PageFile(name: card.title, html: html), preview: SharePreview(card.title)) {
                    Label { Text("Download") } icon: { Image("ic_download") }
                }
            }
        }
        .buttonStyle(.bordered)
        .sheet(isPresented: $open) {
            NavigationStack {
                IsolatedPage(html: html ?? "")
                    .ignoresSafeArea(edges: .bottom)
                    .navigationTitle(card.title)
                    #if os(iOS)
                    .navigationBarTitleDisplayMode(.inline)
                    #endif
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Close") { open = false } }
                    }
            }
            #if os(macOS)
            .frame(minWidth: 720, minHeight: 540)
            #endif
        }
    }
}

/// A page's HTML handed out as a file (Download: the share sheet saves it).
private struct PageFile: Transferable {
    let name: String
    let html: String

    static var transferRepresentation: some TransferRepresentation {
        DataRepresentation(exportedContentType: .html) { Data($0.html.utf8) }
            .suggestedFileName { "\($0.name).html" }
    }
}

/// A presentation, report or infographic: its title and how it stands,
/// read again while Hearth builds it.
private struct MadeBody: View {
    let card: CopilotCard
    let model: CopilotModel
    @State private var made: CopilotMade?
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(made.map { $0.title.isEmpty ? card.title : $0.title } ?? card.title).font(.headline)
            if let state { Text(state).font(.subheadline).foregroundStyle(Color(colours.muted)) }
        }
        .task(id: card.key) {
            while !Task.isCancelled {
                made = await model.made(card.made, card.key) ?? made
                if made?.status != "building" { break }
                try? await Task.sleep(for: .seconds(3))
            }
        }
    }

    private var state: String? {
        switch made?.status {
        case "building": "Building"
        case "failed": "Could not be made"
        case "done": "Ready"
        default: nil
        }
    }
}

/// A proposal (send this mail, add this event): its fields, and Confirm
/// and Decline while it waits.
struct ProposalCardView: View {
    let proposal: CopilotProposal
    let enabled: Bool
    let decide: (Bool) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(proposal.summary).font(.headline)
            ForEach(Array(proposal.fields.enumerated()), id: \.offset) { _, f in
                VStack(alignment: .leading, spacing: 1) {
                    Text(f.label).font(.caption).foregroundStyle(Color(colours.muted))
                    Text(f.value).font(.subheadline)
                }
            }
            if proposal.state == "pending" {
                HStack {
                    Button("Confirm") { decide(true) }.buttonStyle(.borderedProminent)
                    Button("Decline") { decide(false) }.buttonStyle(.bordered)
                }
                .disabled(!enabled)
            } else if !proposal.result.isEmpty {
                Text(proposal.result).font(.subheadline).foregroundStyle(Color(colours.muted))
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 20))
        // A container, so Confirm and Decline stay themselves inside it.
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("copilot.proposal")
    }
}

/// The page's web view: its own non-persistent store (no cookie, cache or
/// storage of Hearth's, nothing kept), every load but the page itself
/// blocked by a content rule, no navigation away, no windows.
struct IsolatedPage: View {
    let html: String

    var body: some View {
        IsolatedWeb(html: html)
    }
}

/// The rule list that blocks every load over a network or from disk
/// (http, https, ws, wss, ftp, file): the page's own HTML string needs
/// none. Only those schemes: a rule on every URL also blocked the page's
/// own document (about:blank), which then showed blank; data: and blob:
/// stay, as they come from the page itself.
@MainActor
private enum NoNetwork {
    static var rules: WKContentRuleList?
    static let json = #"[{"trigger":{"url-filter":"^(https?|wss?|ftp|file):"},"action":{"type":"block"}}]"#

    static func list() async -> WKContentRuleList? {
        if let rules { return rules }
        rules = try? await WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "copilot-no-network-2", encodedContentRuleList: json)
        return rules
    }
}

/// Refuses every navigation but the first load of the string
/// (CopilotPagePolicy): links, window.location, form posts, frames and
/// every scheme, the app's own included. No window opens (createWebViewWith
/// answers nil) and the page gets no message handler: nothing is added to
/// its user content controller but the content rule.
@MainActor
private final class PageGuard: NSObject, WKNavigationDelegate, WKUIDelegate {
    /// The page's own string has not loaded yet.
    private var first = true

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        let ok = CopilotPagePolicy.allows(action.request.url, first: first && action.targetFrame?.isMainFrame == true)
        if ok { first = false }
        return ok ? .allow : .cancel
    }

    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
                 windowFeatures: WKWindowFeatures) -> WKWebView? { nil }
}

#if os(iOS)
private struct IsolatedWeb: UIViewRepresentable {
    let html: String
    func makeCoordinator() -> PageGuard { PageGuard() }
    func makeUIView(context: Context) -> WKWebView { make(html, context.coordinator) }
    func updateUIView(_ view: WKWebView, context: Context) {}
}
#else
private struct IsolatedWeb: NSViewRepresentable {
    let html: String
    func makeCoordinator() -> PageGuard { PageGuard() }
    func makeNSView(context: Context) -> WKWebView { make(html, context.coordinator) }
    func updateNSView(_ view: WKWebView, context: Context) {}
}
#endif

@MainActor
private func make(_ html: String, _ guardian: PageGuard) -> WKWebView {
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.defaultWebpagePreferences.allowsContentJavaScript = true
    config.preferences.javaScriptCanOpenWindowsAutomatically = false
    let view = WKWebView(frame: .zero, configuration: config)
    // No link preview (long press, force click): its Open would follow a
    // link out of the card.
    view.allowsLinkPreview = false
    view.navigationDelegate = guardian
    view.uiDelegate = guardian
    Task {
        // The page loads only once nothing can leave it.
        if let rules = await NoNetwork.list() { config.userContentController.add(rules) }
        view.loadHTMLString(html, baseURL: nil)
    }
    return view
}
