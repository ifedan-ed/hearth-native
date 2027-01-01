// A turn's results as cards (a figure or picture, a page, a file, a
// presentation, report or infographic) and its proposals, as the web's
// views draw them (views/*.tsx).
//
// A page is the HTML string Hearth sent, in a web view of its own:
// scripts on, no network, no session, nothing kept. Hearth's figures,
// slides and posters are SVG, which neither UIKit nor AppKit draws: each
// is shown by the same isolated web view, as a picture only (no scripts,
// no touches; the card's own buttons act), in the card's native frame.

import HearthCore
import HearthKit
import SwiftUI
import WebKit

struct ResultCardView: View {
    let card: CopilotCard
    let model: CopilotModel
    let link: (String) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            switch card.kind {
            case .picture: PictureBody(card: card, model: model, link: link)
            case .page: PageBody(card: card, model: model, link: link)
            case .file: FileBody(card: card, link: link)
            case .made: MadeBody(card: card, model: model, link: link)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 20))
        // A container, so the card's buttons keep their own identifiers.
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("copilot.card.\(card.kind)")
    }
}

/// Show in Files for what is in Files, else Save to Files (the Copilot
/// may not use Files: what it made stays in the chat until saved).
private struct SaveOrShow: View {
    /// Where it is in Files (empty: not saved yet).
    let path: String
    let save: () async -> CopilotSaved?
    let link: (String) -> Void
    @State private var saved: CopilotSaved?
    @State private var saving = false

    var body: some View {
        let at = saved?.path ?? path
        if at.isEmpty {
            Button {
                saving = true
                Task {
                    saved = await save()
                    saving = false
                }
            } label: { Label { Text("Save to Files") } icon: { Image("ic_save") } }
                .buttonStyle(.borderedProminent)
                .disabled(saving)
                .accessibilityIdentifier("copilot.saveToFiles")
        } else {
            Button("Show in Files") { link(CopilotModel.filesLink(at)) }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("copilot.showInFiles")
        }
    }
}

/// A file's bytes for the share sheet (Download), fetched when asked for.
private struct DownloadButton: View {
    let fetch: () async -> URL?
    @State private var file: URL?
    @State private var fetching = false

    var body: some View {
        Group {
            if let file {
                ShareLink(item: file) { Label { Text("Download") } icon: { Image("ic_download") } }
            } else {
                Button {
                    fetching = true
                    Task {
                        file = await fetch()
                        fetching = false
                    }
                } label: { Label { Text("Download") } icon: { Image("ic_download") } }
                    .disabled(fetching)
            }
        }
        .buttonStyle(.bordered)
        .accessibilityIdentifier("copilot.download")
    }
}

private struct FileBody: View {
    let card: CopilotCard
    let link: (String) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(card.title).font(.headline).lineLimit(2)
            let line = [card.detail, card.path].filter { !$0.isEmpty }.joined(separator: " · ")
            if !line.isEmpty { Text(line).font(.subheadline).foregroundStyle(Color(colours.muted)) }
        }
        if !card.path.isEmpty {
            Button("Show in Files") { link(CopilotModel.filesLink(card.path)) }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("copilot.showInFiles")
        }
    }
}

/// A figure, chart or picture; a tap shows it larger with Download and
/// Save to Files.
private struct PictureBody: View {
    let card: CopilotCard
    let model: CopilotModel
    let link: (String) -> Void
    @Environment(\.colorScheme) private var scheme
    @State private var path: String?
    @State private var big = false

    var body: some View {
        let ratio = card.width > 0 && card.height > 0 ? CGFloat(card.width) / CGFloat(card.height) : 4 / 3
        Button { big = true } label: {
            Group {
                if let path { PictureFile(path: path) } else { Color.clear }
            }
            // An SVG's web view takes no touch: the press is the button's.
            .allowsHitTesting(false)
            .aspectRatio(ratio, contentMode: .fit)
            .clipShape(RoundedRectangle(cornerRadius: 12))
            .contentShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(card.title)
        .accessibilityIdentifier("copilot.picture")
        .task(id: scheme) { path = await model.picture(card.key, dark: scheme == .dark && card.figure) }
        if !card.figure { Text(card.title).font(.subheadline) }
        CardButtons {
            SaveOrShow(path: card.path, save: { await model.savePicture(card.key) }, link: link)
            DownloadButton { await model.pictureFile(card.key, title: card.title) }
        }
        .sheet(isPresented: $big) {
            NavigationStack {
                Group {
                    if let path { PictureFile(path: path) } else { ProgressView() }
                }
                .aspectRatio(ratio, contentMode: .fit)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding()
                .navigationTitle(card.title)
                #if os(iOS)
                .navigationBarTitleDisplayMode(.inline)
                #endif
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Close") { big = false } }
                    ToolbarItem(placement: .primaryAction) {
                        DownloadButton { await model.pictureFile(card.key, title: card.title) }
                    }
                }
            }
            #if os(macOS)
            .frame(minWidth: 640, minHeight: 480)
            #endif
        }
    }
}

/// A picture file on the device: SVG in the isolated web view (a picture
/// only), anything else as an image.
struct PictureFile: View {
    let path: String

    var body: some View {
        if Self.isSvg(path) {
            // A web view of its own per file: it never loads anew.
            IsolatedWeb(html: Self.page(path), picture: true).id(path)
        } else if let image = PlatformImage(contentsOfFile: path) {
            platformPicture(image).resizable().scaledToFit()
        } else {
            Color.clear
        }
    }

    /// Whether the file is SVG (text, where the others start with their
    /// own bytes).
    static func isSvg(_ path: String) -> Bool {
        guard let h = FileHandle(forReadingAtPath: path) else { return false }
        defer { try? h.close() }
        let head = String(decoding: (try? h.read(upToCount: 256)) ?? Data(), as: UTF8.self)
        return head.contains("<svg") || head.hasPrefix("<?xml")
    }

    /// A page holding the SVG as a picture (an <img>: none of its scripts
    /// run), as wide as the frame.
    static func page(_ path: String) -> String {
        let b64 = (try? Data(contentsOf: URL(fileURLWithPath: path)))?.base64EncodedString() ?? ""
        return """
            <!doctype html><html><head><meta name="viewport" content="width=device-width,initial-scale=1">\
            <style>html,body{margin:0;padding:0;background:transparent;overflow:hidden}\
            img{display:block;width:100%;height:100vh;object-fit:contain}</style></head>\
            <body><img alt="" src="data:image/svg+xml;base64,\(b64)"></body></html>
            """
    }
}

private struct PageBody: View {
    let card: CopilotCard
    let model: CopilotModel
    let link: (String) -> Void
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
        CardButtons {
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
        SaveOrShow(path: card.path, save: { await model.savePage(card.key) }, link: link)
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

private struct PageFile: Transferable {
    let name: String
    let html: String

    static var transferRepresentation: some TransferRepresentation {
        DataRepresentation(exportedContentType: .html) { Data($0.html.utf8) }
            .suggestedFileName { "\($0.name).html" }
    }
}

/// A presentation, report or infographic: its line of state while it is
/// built (followed every few seconds), then its slides (a viewer), its
/// sections or its poster, with Save to Files or Show in Files, Download
/// and a presentation's theme.
private struct MadeBody: View {
    let card: CopilotCard
    let model: CopilotModel
    let link: (String) -> Void
    @State private var made: CopilotMade?
    @State private var poster: String?
    /// Where it was saved from here (its path).
    @State private var savedPath: String?
    @State private var busy = false
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(made.map { $0.title.isEmpty ? card.title : $0.title } ?? card.title).font(.headline)
            Text(made?.line ?? "Planning").font(.subheadline)
                .foregroundStyle(made?.status == "failed" ? Color(colours.danger) : Color(colours.muted))
                .accessibilityIdentifier("copilot.made.line")
        }
        .task(id: card.key) {
            while !Task.isCancelled {
                made = await model.made(card.made, card.key) ?? made
                if made?.status != "building" { break }
                try? await Task.sleep(for: .seconds(3))
            }
            if card.made == "infographic", made?.status == "done" { poster = await model.poster(card.key) }
        }
        if let made {
            switch card.made {
            case "presentation": if !made.parts.isEmpty { Slides(card: card, model: model, made: made) }
            case "report": Sections(parts: made.parts)
            default:
                if let poster {
                    PictureFile(path: poster)
                        .aspectRatio(made.width > 0 && made.height > 0 ? made.width / made.height : 0.7, contentMode: .fit)
                        .clipShape(RoundedRectangle(cornerRadius: 12))
                }
            }
            if made.status == "done", made.mine { actions(made) }
        }
    }

    private func actions(_ m: CopilotMade) -> some View {
        CardButtons {
            if let p = savedPath {
                Button("Show in Files") { link(CopilotModel.filesLink(p)) }
                    .buttonStyle(.borderedProminent)
                    .accessibilityIdentifier("copilot.showInFiles")
            } else if m.saved != 0 {
                // Saved before, where Hearth saves it: the top of Files.
                Button("Show in Files") { link("/files/id/\(m.saved)") }
                    .buttonStyle(.borderedProminent)
                    .accessibilityIdentifier("copilot.showInFiles")
            } else {
                Button {
                    busy = true
                    Task {
                        savedPath = await model.saveMade(card.made, card.key)?.path
                        busy = false
                    }
                } label: { Label { Text("Save to Files") } icon: { Image("ic_save") } }
                    .buttonStyle(.borderedProminent)
                    .disabled(busy)
                    .accessibilityIdentifier("copilot.saveToFiles")
            }
            DownloadButton { await model.madeFile(card.made, card.key, title: m.title) }
            if card.made == "presentation", m.themes.count > 1 {
                Menu {
                    ForEach(m.themes, id: \.id) { t in
                        Button {
                            busy = true
                            Task {
                                made = await model.retheme(card.key, t.id) ?? made
                                savedPath = nil
                                busy = false
                            }
                        } label: {
                            if t.id == m.theme { Label(t.name, systemImage: "checkmark") } else { Text(t.name) }
                        }
                    }
                } label: { Text("Theme") }
                    .disabled(busy)
                    .accessibilityIdentifier("copilot.theme")
            }
        }
    }
}

/// A presentation's slides: the one shown, its title and "n / m", the
/// arrows; a tap opens it full screen.
private struct Slides: View {
    let card: CopilotCard
    let model: CopilotModel
    let made: CopilotMade
    @State private var at = 0
    @State private var path: String?
    @State private var full = false
    @Environment(\.colours) private var colours

    var body: some View {
        let parts = made.parts
        let n = min(at, parts.count - 1)
        let slide = parts[n]
        VStack(alignment: .leading, spacing: 6) {
            Button { full = true } label: {
                Group {
                    if slide.ready, let path { PictureFile(path: path) } else {
                        Text(slide.title).font(.subheadline).foregroundStyle(Color(colours.muted))
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                }
                .aspectRatio(16 / 9, contentMode: .fit)
                .background(Color(colours.page), in: RoundedRectangle(cornerRadius: 10))
                .clipShape(RoundedRectangle(cornerRadius: 10))
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Slide \(n + 1): \(slide.title)")
            .accessibilityIdentifier("copilot.slide")
            HStack {
                Text(slide.title).font(.subheadline).lineLimit(1)
                Spacer()
                SlideArrows(at: $at, count: parts.count)
            }
        }
        .task(id: "\(n)-\(slide.version)") {
            path = slide.ready ? await model.slide(card.key, UInt32(n + 1), version: slide.version) : nil
        }
        .sheet(isPresented: $full) {
            SlideViewer(card: card, model: model, made: made, at: $at)
        }
    }
}

/// "‹ n / m ›" between slides.
private struct SlideArrows: View {
    @Binding var at: Int
    let count: Int

    var body: some View {
        HStack(spacing: 2) {
            Button { at -= 1 } label: { Label { Text("Previous slide") } icon: { Image("ic_chevron_left") } }
                .disabled(at == 0)
                .accessibilityIdentifier("copilot.slide.previous")
            Text("\(at + 1) / \(count)").font(.footnote.monospacedDigit())
            Button { at += 1 } label: { Label { Text("Next slide") } icon: { Image("ic_chevron_right") } }
                .disabled(at >= count - 1)
                .accessibilityIdentifier("copilot.slide.next")
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.borderless)
    }
}

/// The slides full screen, one at a time.
private struct SlideViewer: View {
    let card: CopilotCard
    let model: CopilotModel
    let made: CopilotMade
    @Binding var at: Int
    @State private var path: String?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let slide = made.parts[min(at, made.parts.count - 1)]
        NavigationStack {
            Group {
                if let path { PictureFile(path: path) } else { ProgressView() }
            }
            .aspectRatio(16 / 9, contentMode: .fit)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .padding()
            .navigationTitle(slide.title)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } }
                ToolbarItem(placement: .primaryAction) { SlideArrows(at: $at, count: made.parts.count) }
            }
            .task(id: "\(at)-\(slide.version)") {
                path = slide.ready ? await model.slide(card.key, UInt32(at + 1), version: slide.version) : nil
            }
        }
        #if os(macOS)
        .frame(minWidth: 720, minHeight: 480)
        #endif
        .accessibilityIdentifier("copilot.slides")
    }
}

/// A report's sections: heading, first words or what they hold.
private struct Sections: View {
    let parts: [CopilotMadePart]
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(parts.enumerated()), id: \.offset) { i, p in
                VStack(alignment: .leading, spacing: 1) {
                    Text("\(i + 1). \(p.title)").font(.subheadline.weight(.semibold))
                    if !p.detail.isEmpty {
                        Text(p.detail).font(.footnote).foregroundStyle(Color(colours.muted)).lineLimit(2)
                    }
                }
            }
        }
        .accessibilityIdentifier("copilot.sections")
    }
}

/// A proposal: what will be done and each field as it will be used (a
/// document's text formatted, a file's changes as a diff, a drawing as
/// the picture), Confirm and Decline while it waits; its state after,
/// with Open when it made something.
struct ProposalCardView: View {
    let proposal: CopilotProposal
    let enabled: Bool
    let link: (String) -> Void
    let decide: (Bool) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                Text(proposal.summary).font(.headline)
                Spacer()
                if let state { Text(state).font(.subheadline).foregroundStyle(Color(colours.muted)) }
            }
            ForEach(Array(proposal.fields.enumerated()), id: \.offset) { _, f in field(f) }
            if proposal.state == "pending" {
                CardButtons {
                    Button("Confirm") { decide(true) }.buttonStyle(.borderedProminent)
                        .accessibilityIdentifier("copilot.confirm")
                    Button("Decline") { decide(false) }.buttonStyle(.bordered)
                        .accessibilityIdentifier("copilot.decline")
                }
                .disabled(!enabled)
            } else if proposal.state == "failed", !proposal.result.isEmpty {
                Text(proposal.result).font(.subheadline).foregroundStyle(Color(colours.danger))
            }
            if proposal.state == "done", !proposal.link.isEmpty {
                Button { link(proposal.link) } label: { Label { Text("Open") } icon: { Image("ic_open") } }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("copilot.proposal.open")
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 20))
        // A container, so Confirm and Decline stay themselves inside it.
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("copilot.proposal")
    }

    /// The state's word once decided (the web's).
    private var state: String? {
        switch proposal.state {
        case "done": "Done"
        case "declined": "Declined"
        case "failed": "Failed"
        default: nil
        }
    }

    @ViewBuilder private func field(_ f: CopilotField) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(f.label).font(.caption).foregroundStyle(Color(colours.muted))
            if f.markdown {
                MdBlocksView(blocks: copilotMarkdown(text: f.value), actions: MdActions(cite: { _ in }, link: link))
            } else if f.label == "Changes", ["edit_file", "edit_space_page"].contains(proposal.tool) {
                Diff(text: f.value)
            } else if f.picture {
                ProposalDrawing(svg: f.value, label: f.label)
            } else {
                Text(f.value).font(.subheadline).textSelection(.enabled)
            }
        }
    }
}

/// A drawing on a proposal (an SVG Hearth cleaned: write_svg's, or one
/// create_file writes): the picture in the isolated web view, never its
/// text; a tap shows it larger.
private struct ProposalDrawing: View {
    let svg: String
    let label: String
    @State private var big = false

    var body: some View {
        let page = Self.page(svg)
        Button { big = true } label: {
            // The web view takes no touch: the press is the button's (a
            // UIKit view under the label kept the tap from it).
            IsolatedWeb(html: page, picture: true)
                .allowsHitTesting(false)
                .aspectRatio(4 / 3, contentMode: .fit)
                .clipShape(RoundedRectangle(cornerRadius: 12))
                .contentShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityIdentifier("copilot.proposal.drawing")
        .sheet(isPresented: $big) {
            NavigationStack {
                IsolatedWeb(html: page, picture: true)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .padding()
                    .navigationTitle(label)
                    #if os(iOS)
                    .navigationBarTitleDisplayMode(.inline)
                    #endif
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) {
                            Button("Close") { big = false }.accessibilityIdentifier("copilot.proposal.drawing.close")
                        }
                    }
            }
            #if os(macOS)
            .frame(minWidth: 640, minHeight: 480)
            #endif
        }
    }

    /// A page holding the drawing as a picture (an <img>: none of its
    /// scripts run), fitted to the frame.
    static func page(_ svg: String) -> String {
        let b64 = Data(svg.utf8).base64EncodedString()
        return """
            <!doctype html><html><head><meta name="viewport" content="width=device-width,initial-scale=1">\
            <style>html,body{margin:0;background:transparent;overflow:hidden}\
            img{display:block;width:100%;height:100vh;object-fit:contain}</style></head>\
            <body><img alt="" src="data:image/svg+xml;base64,\(b64)"></body></html>
            """
    }
}

/// A unified diff, a row a line: added and removed lines marked.
private struct Diff: View {
    let text: String
    @Environment(\.colours) private var colours

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(text.split(separator: "\n", omittingEmptySubsequences: false).enumerated()), id: \.offset) { _, l in
                    Text(l.isEmpty ? " " : String(l))
                        .font(.footnote.monospaced())
                        .padding(.horizontal, 6)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(tint(l))
                }
            }
        }
        .accessibilityLabel("Changes")
    }

    private func tint(_ l: Substring) -> Color {
        if l.hasPrefix("@@") { return Color(colours.muted).opacity(0.15) }
        if l.hasPrefix("+") { return Color.green.opacity(0.18) }
        if l.hasPrefix("-") { return Color(colours.danger).opacity(0.18) }
        return .clear
    }
}

/// The page's web view: its own non-persistent store (no cookie, cache or
/// storage of Hearth's, nothing kept), every load but the page itself
/// blocked by a content rule, no navigation away, no windows.
struct IsolatedPage: View {
    let html: String

    var body: some View {
        IsolatedWeb(html: html, picture: false)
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
final class PageGuard: NSObject, WKNavigationDelegate, WKUIDelegate {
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

/// The isolated web view: a page (scripts on, touches on) or a picture
/// (`picture`: scripts off, no touches, no scrolling, see-through), so
/// the card's own buttons and taps act on it.
#if os(iOS)
struct IsolatedWeb: UIViewRepresentable {
    let html: String
    var picture = false
    func makeCoordinator() -> PageGuard { PageGuard() }
    func makeUIView(context: Context) -> WKWebView {
        let view = make(html, picture: picture, context.coordinator)
        if picture {
            view.isUserInteractionEnabled = false
            view.isOpaque = false
            view.backgroundColor = .clear
            view.scrollView.backgroundColor = .clear
            view.scrollView.isScrollEnabled = false
        }
        return view
    }
    func updateUIView(_ view: WKWebView, context: Context) {}
}
#else
struct IsolatedWeb: NSViewRepresentable {
    let html: String
    var picture = false
    func makeCoordinator() -> PageGuard { PageGuard() }
    func makeNSView(context: Context) -> WKWebView {
        let view = make(html, picture: picture, context.coordinator)
        if picture { view.setValue(false, forKey: "drawsBackground") }
        return view
    }
    func updateNSView(_ view: WKWebView, context: Context) {}
}
#endif

@MainActor
private func make(_ html: String, picture: Bool, _ guardian: PageGuard) -> WKWebView {
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.defaultWebpagePreferences.allowsContentJavaScript = !picture
    config.preferences.javaScriptCanOpenWindowsAutomatically = false
    let view = WKWebView(frame: .zero, configuration: config)
    // No link preview (long press, force click): its Open would follow a
    // link out of the card.
    view.allowsLinkPreview = false
    view.navigationDelegate = guardian
    view.uiDelegate = guardian
    Task {
        // The page loads only once nothing can leave it: without the rule
        // it does not load at all.
        guard let rules = await NoNetwork.list() else { return }
        config.userContentController.add(rules)
        view.loadHTMLString(html, baseURL: nil)
    }
    return view
}

/// A card's buttons in a row, or one under another when the row does not
/// fit (the largest text sizes: in a row their words broke mid-word).
struct CardButtons<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack { content() }
            VStack(alignment: .leading) { content() }
        }
    }
}
