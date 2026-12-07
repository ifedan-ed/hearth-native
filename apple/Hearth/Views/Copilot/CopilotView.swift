// The Copilot (plan section 7): its chats and the chat open. Phones show
// one at a time (the chat first; its bar's Chats button shows the list);
// iPad and the Mac show the list beside the chat. It opens from the
// button that leads the bars of Home, Files, Notes and the Library
// (section 0), over the shell.

import HearthCore
import HearthKit
import SwiftUI

/// Whether the Copilot is shown over the shell, and whether the account
/// has it (its button shows then). Shared: toolbar items are drawn by the
/// window's toolbar on the Mac, outside the stack's environment.
@MainActor
@Observable
final class CopilotPresence {
    static let shared = CopilotPresence()
    var shown = false
    var available = false
}

/// The Copilot's button, on the leading side of a main place's bar.
struct CopilotToolbarButton: ToolbarContent {
    var body: some ToolbarContent {
        if CopilotPresence.shared.available {
            ToolbarItem(placement: Self.placement) {
                Button { CopilotPresence.shared.shown = true } label: {
                    Label { Text("Copilot") } icon: { Image("ic_copilot") }
                }
                .accessibilityIdentifier("copilot.open")
            }
        }
    }

    static var placement: ToolbarItemPlacement {
        #if os(iOS)
        .topBarLeading
        #else
        .navigation
        #endif
    }
}

/// The Copilot over the shell: a full screen on phones, a large sheet on
/// iPad and the Mac.
struct CopilotPresentation: ViewModifier {
    @Environment(AppModel.self) private var app

    func body(content: Content) -> some View {
        @Bindable var presence = CopilotPresence.shared
        content
            .onChange(of: app.copilot != nil, initial: true) { presence.available = app.copilot != nil }
            #if os(iOS)
            .fullScreenCover(isPresented: $presence.shown) { screen }
            #else
            .sheet(isPresented: $presence.shown) { screen.frame(minWidth: 860, minHeight: 600) }
            #endif
    }

    @ViewBuilder private var screen: some View {
        if let copilot = app.copilot {
            CopilotScreen(model: copilot, core: app.core) { link in
                // A Hearth link (a source, Show in Files): the app's own
                // place, the Copilot closed over it; else the browser.
                let url = URL(string: link, relativeTo: app.links.origin)?.absoluteURL
                guard let url else { return }
                if app.open(url) {
                    CopilotPresence.shared.shown = false
                } else {
                    #if os(iOS)
                    UIApplication.shared.open(url)
                    #else
                    NSWorkspace.shared.open(url)
                    #endif
                }
            }
        }
    }
}

struct CopilotScreen: View {
    let model: CopilotModel
    let core: any HearthProtocol
    let link: (String) -> Void
    @Environment(\.horizontalSizeClass) private var size
    @State private var listing = false
    @State private var attaching = false

    var body: some View {
        Group {
            if size == .compact {
                NavigationStack {
                    ChatView(model: model, wide: false, list: { listing = true }, link: link, attach: { attaching = true })
                        .navigationDestination(isPresented: $listing) {
                            ChatList(model: model) { id in
                                listing = false
                                Task { await model.open(id) }
                            }
                        }
                }
            } else {
                NavigationSplitView {
                    ChatList(model: model) { id in Task { await model.open(id) } }
                        .toolbar { closeItem }
                } detail: {
                    NavigationStack {
                        ChatView(model: model, wide: true, list: nil, link: link, attach: { attaching = true })
                    }
                }
            }
        }
        .sheet(isPresented: $attaching) {
            AttachPicker(core: core) { id in
                attaching = false
                Task { await model.attach(id) }
            }
        }
        .task {
            if model.chat == nil { model.newChat() }
            await model.refresh()
        }
    }

    private var closeItem: some ToolbarContent {
        ToolbarItem(placement: .cancellationAction) {
            Button("Close") { CopilotPresence.shared.shown = false }.accessibilityIdentifier("copilot.close")
        }
    }
}

/// The chats, pinned first then newest, read from the device at once.
private struct ChatList: View {
    let model: CopilotModel
    let open: (Int64) -> Void
    @State private var deleting: CopilotChat?

    var body: some View {
        List {
            ForEach(model.chats, id: \.id) { c in
                Button { open(c.id) } label: {
                    HStack {
                        if c.pinned { Image("ic_pin").resizable().frame(width: 16, height: 16) }
                        Text(c.title.isEmpty ? "New chat" : c.title).lineLimit(1)
                    }
                }
                .buttonStyle(.plain)
                .swipeActions {
                    Button(role: .destructive) { deleting = c } label: { Label { Text("Delete") } icon: { Image("ic_delete") } }
                }
                .contextMenu {
                    Button(role: .destructive) { deleting = c } label: { Label { Text("Delete") } icon: { Image("ic_delete") } }
                }
                .accessibilityIdentifier("copilot.chat.\(c.title)")
            }
        }
        .overlay { if model.chats.isEmpty { Text("No chats").foregroundStyle(.secondary) } }
        .navigationTitle("Chats")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button { model.newChat(); open(0) } label: { Label { Text("New chat") } icon: { Image("ic_compose") } }
                    .accessibilityIdentifier("copilot.new")
            }
        }
        .accessibilityIdentifier("copilot.chats")
        .alert("Delete \(deleting?.title ?? "")?", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } })) {
            Button("Delete", role: .destructive) {
                if let c = deleting { Task { await model.delete(c.id) } }
            }
            Button("Cancel", role: .cancel) {}
        }
        .onAppear { model.reload() }
    }
}

/// The chat open: its turns, the answer drawn as it streams, the field.
private struct ChatView: View {
    let model: CopilotModel
    let wide: Bool
    let list: (() -> Void)?
    let link: (String) -> Void
    let attach: () -> Void

    /// Where the chat is scrolled: at its end from the first draw.
    @State private var position = ScrollPosition(edge: .bottom)
    /// Whether the chat follows its end as it grows: only while the person
    /// is at the end (within about a line). Scrolling up stops it until
    /// they come back down or tap Jump to latest (Maintainer, 2026-12-07: the
    /// answer kept pulling him down while he read above).
    @State private var follows = true
    /// Whether the end is in view (within about a line), as last scrolled.
    @State private var atEnd = true
    /// The person is moving the chat now.
    @State private var moving = false
    /// Words came below while the chat did not follow: Jump to latest shows.
    @State private var newBelow = false

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 20) {
                if model.more {
                    Button("More") { Task { await model.older() } }.frame(maxWidth: .infinity)
                }
                ForEach(model.turns, id: \.key) { t in
                    TurnView(model: model, turn: t, isLast: t.key == model.turns.last?.key, link: link)
                }
            }
            .frame(maxWidth: 760)
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity)
            // The end is kept in view from here, after each layout, not
            // when the turn changes: a scroll asked for at the change ran
            // before the new layout, so what the change added was left out
            // of view. When a turn finished, its actions row (Copy, Answer
            // again, Summary), about 100 pt tall at the largest text
            // sizes, lay under the field, where no tap could reach it.
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { _ in
                if follows { position.scrollTo(edge: .bottom) } else if model.writing { newBelow = true }
            }
        }
        .accessibilityIdentifier("copilot.turns")
        .scrollPosition($position)
        // Whether the end is in view, within about a line (40 pt).
        .onScrollGeometryChange(for: Bool.self) { g in
            g.contentOffset.y + g.containerSize.height - g.contentInsets.bottom >= g.contentSize.height - 40
        } action: { _, end in
            atEnd = end
            // Only the person's own scrolling decides the following.
            if moving { follows = end }
            if end { newBelow = false }
        }
        .onScrollPhaseChange { _, phase in
            moving = phase != .idle && phase != .animating
            if moving { follows = atEnd }
        }
        // A new question (a new turn), once: to its end, following again.
        // A new word moves nothing here; the layout above follows it only
        // while the person is at the end.
        .onChange(of: model.turns.last?.key) {
            follows = true
            newBelow = false
            position.scrollTo(edge: .bottom)
        }
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 8) {
                // While words come below a chat scrolled up: back to them,
                // following again.
                if !follows && newBelow {
                    Button {
                        follows = true
                        newBelow = false
                        position.scrollTo(edge: .bottom)
                    } label: {
                        Label("Jump to latest", systemImage: "arrow.down")
                    }
                    .buttonStyle(.glass)
                    .accessibilityIdentifier("copilot.jump")
                }
                Composer(model: model, attach: attach)
            }
        }
        .navigationTitle(model.title.isEmpty ? "Copilot" : model.title)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .toolbar {
            if !wide {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { CopilotPresence.shared.shown = false }.accessibilityIdentifier("copilot.close")
                }
            }
            if let list {
                ToolbarItem(placement: .primaryAction) {
                    Button(action: list) { Label { Text("Chats") } icon: { Image("ic_history") } }
                        .accessibilityIdentifier("copilot.list")
                }
            }
            ToolbarItem(placement: .primaryAction) {
                Button { model.newChat() } label: { Label { Text("New chat") } icon: { Image("ic_compose") } }
                    .accessibilityIdentifier("copilot.newChat")
            }
        }
        .sheet(isPresented: Binding(get: { model.summary != nil }, set: { if !$0 { model.summary = nil } })) {
            SummaryView(rows: model.turns.first { $0.key == model.summary }?.summary ?? [])
                #if os(iOS)
                .presentationDetents(wide ? [.large] : [.medium, .large])
                #else
                .frame(minWidth: 460, minHeight: 420)
                #endif
        }
        .alert(model.notice ?? "", isPresented: Binding(get: { model.notice != nil }, set: { if !$0 { model.noticeSeen() } })) {
            Button("OK") { model.noticeSeen() }
        }
    }
}

/// One turn: the question, then its answer's parts as Show steps says.
private struct TurnView: View {
    let model: CopilotModel
    let turn: CopilotTurn
    let isLast: Bool
    let link: (String) -> Void
    @Environment(\.colours) private var colours
    /// A citation tapped: its source in a small sheet, with Open.
    @State private var source: CopilotSource?

    var body: some View {
        let steps = model.prefs.steps
        VStack(alignment: .leading, spacing: 12) {
            question
            if turn.live, let working = turn.working {
                switch steps {
                case .hidden: if !answered { Dots() }
                case .summary: WorkingLine(label: working) { model.summary = turn.key }
                case .listed: EmptyView()
                }
            }
            ForEach(Array(turn.parts.enumerated()), id: \.offset) { _, p in part(p, steps) }
            if !turn.error.isEmpty {
                Text(turn.error).font(.subheadline).foregroundStyle(Color(colours.danger))
                    .accessibilityIdentifier("copilot.error")
            }
            if !turn.live { actions(steps) }
        }
        // A container, so the live line, the answer and the actions keep
        // their own identifiers (without it "copilot.turn" covered the
        // live line's "copilot.working", and VoiceOver and the UI tests
        // could not tell it apart).
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("copilot.turn")
        .sheet(item: $source) { s in
            SourceSheet(source: s) { link(s.link) }
        }
    }

    private var answered: Bool {
        turn.parts.contains { if case .answer = $0 { true } else { false } }
    }

    private var question: some View {
        VStack(alignment: .trailing, spacing: 6) {
            questionText
                .padding(.horizontal, 16).padding(.vertical, 10)
                .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 20))
            ForEach(turn.attachments, id: \.self) { name in
                Label { Text(name).lineLimit(1) } icon: { Image("ic_attach") }.font(.caption)
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
    }

    /// The question's words, selectable in place (iPhone and iPad: the
    /// system's handles; the Mac: SwiftUI's selection).
    @ViewBuilder private var questionText: some View {
        #if os(iOS)
        SelectableQuestion(text: turn.question)
        #else
        Text(turn.question).textSelection(.enabled)
        #endif
    }

    @ViewBuilder private func part(_ p: CopilotPart, _ steps: CopilotSteps) -> some View {
        switch p {
        case .activity(_, let rows):
            if steps == .listed { ListedSteps(rows: rows) { model.summary = turn.key } }
        case .answer(_, let blocks, let cited, _):
            // Selectable text once the turn is done; while it streams,
            // SwiftUI's text, which takes each new word without redoing
            // the whole answer's layout.
            MdBlocksView(blocks: blocks, actions: MdActions(cite: { n in
                source = cited.first(where: { Int($0.n) == n })
            }, link: link), selectable: !turn.live)
            // A container, so the answer's links and tables keep their
            // own identities under "copilot.answer" (on its own the
            // identifier was stamped on every block of the answer).
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("copilot.answer")
            if !cited.isEmpty { Sources(cited: cited) { source = $0 } }
        case .card(let card):
            ResultCardView(card: card, model: model, link: link)
        case .proposal(let proposal):
            ProposalCardView(proposal: proposal, enabled: !model.writing) { yes in
                model.decide(turn.key, action: proposal.id, yes: yes)
            }
        }
    }

    /// The answer's actions, once it is done.
    private func actions(_ steps: CopilotSteps) -> some View {
        HStack(spacing: 4) {
            let text = turn.parts.compactMap { p -> String? in if case .answer(_, _, _, let t) = p { t } else { nil } }.joined(separator: "\n\n")
            if !text.isEmpty {
                Button { copy(text) } label: { Label { Text("Copy") } icon: { Image("ic_copy") } }
                    .labelStyle(.iconOnly)
            }
            if isLast, !model.writing {
                Button { model.again(turn.key) } label: { Label { Text("Answer again") } icon: { Image("ic_again") } }
                    .labelStyle(.iconOnly)
                    .accessibilityIdentifier("copilot.again")
            }
            if steps != .hidden, !turn.summary.isEmpty {
                Button("Summary") { model.summary = turn.key }.accessibilityIdentifier("copilot.summary.open")
            }
            if turn.unfinished, isLast, !model.writing {
                Button("Continue") { model.goOn(turn.key) }.accessibilityIdentifier("copilot.goOn")
            }
        }
        .buttonStyle(.borderless)
        .foregroundStyle(Color(colours.muted))
    }

    private func copy(_ text: String) {
        #if os(iOS)
        UIPasteboard.general.string = text
        #else
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        #endif
    }
}

/// Show steps: Listed. The steps and thoughts in place.
private struct ListedSteps: View {
    let rows: [CopilotSummaryRow]
    let open: () -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        Button(action: open) {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(rows.enumerated()), id: \.offset) { _, r in
                    HStack(spacing: 10) {
                        Circle().fill(Color(colours.muted)).frame(width: 5, height: 5)
                        Text(words(r)).font(.subheadline).lineLimit(1)
                    }
                }
            }
            .foregroundStyle(Color(colours.muted))
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("copilot.steps")
    }

    private func words(_ r: CopilotSummaryRow) -> String {
        switch r {
        case .step(_, let title, _, _): title
        case .thought(let first, _): first
        case .thinking: "Thinking…"
        }
    }
}

/// The sources an answer cites, as chips in the order cited; a tap shows
/// the source (SourceSheet), as a citation's number does.
private struct Sources: View {
    let cited: [CopilotSource]
    let show: (CopilotSource) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(cited, id: \.n) { s in
                    Button { show(s) } label: {
                        HStack(spacing: 6) {
                            Image(s.kind == "web" ? "ic_globe" : "ic_file").resizable().frame(width: 14, height: 14)
                            Text("\(s.n)  \(s.title)").font(.footnote).lineLimit(1)
                        }
                        .padding(.horizontal, 10).padding(.vertical, 6)
                        .background(Color(colours.fill), in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("copilot.source")
                }
            }
        }
    }
}

/// A source is shown by its number (one per source in an answer).
extension CopilotSource: @retroactive Identifiable {
    public var id: UInt32 { n }
}

/// A cited source, before it opens (Maintainer, 2026-12-07, as the web's
/// card: a tap on a citation no longer opens at once): its number and
/// kind, its title, where it is, and Open.
private struct SourceSheet: View {
    let source: CopilotSource
    let open: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label {
                Text("\(source.n)  \(Self.kindName(source.kind))").font(.subheadline).foregroundStyle(.secondary)
            } icon: {
                Image(source.kind == "web" ? "ic_globe" : "ic_file")
            }
            Text(source.title).font(.headline)
                .accessibilityIdentifier("copilot.source.title")
            if !source.detail.isEmpty {
                Text(source.detail).font(.subheadline).foregroundStyle(.secondary)
            }
            Button {
                dismiss()
                open()
            } label: {
                Text("Open").frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .disabled(source.link.isEmpty)
            .accessibilityIdentifier("copilot.source.open")
        }
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .leading)
        .presentationDetents([.medium, .large])
        // A container, so the title and Open keep their own identifiers.
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("copilot.source.sheet")
    }

    /// The source's kind in a word, as the web's list names it.
    static func kindName(_ kind: String) -> String {
        switch kind {
        case "file": "File"
        case "folder": "Folder"
        case "mail": "Mail"
        case "event": "Event"
        case "contact": "Contact"
        case "task": "Task"
        case "page": "Space page"
        case "item": "Row"
        case "board", "card": "Board"
        case "web": "Web"
        case "paper": "Paper"
        default: "Source"
        }
    }
}

/// The field: files attached, Attach, the model, Send (Stop while it writes).
private struct Composer: View {
    let model: CopilotModel
    let attach: () -> Void
    @State private var text = ""
    /// The field's focus: let go on Send, so the keyboard goes and the
    /// answer has the screen to stream on.
    @FocusState private var typing: Bool
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !model.attached.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack {
                        ForEach(model.attached, id: \.id) { a in
                            Button { Task { await model.unattach(a) } } label: {
                                Label { Text(a.name).lineLimit(1) } icon: { Image("ic_close") }.font(.footnote)
                            }
                            .buttonStyle(.bordered)
                        }
                    }
                }
            }
            TextField("Ask Copilot", text: $text, axis: .vertical)
                .lineLimit(1...6)
                .textFieldStyle(.plain)
                .padding(.horizontal, 8)
                .focused($typing)
                .accessibilityIdentifier("copilot.field")
            HStack {
                Button(action: attach) { Label { Text("Attach") } icon: { Image("ic_attach") } }
                    .labelStyle(.iconOnly)
                    .accessibilityIdentifier("copilot.attach")
                if model.prefs.models.count > 1 {
                    Menu {
                        ForEach(model.prefs.models, id: \.name) { m in
                            Toggle(m.name, isOn: Binding(get: { model.effectiveModel == m.name }, set: { if $0 { model.model = m.name } }))
                        }
                    } label: {
                        Text(model.effectiveModel.isEmpty ? "Model" : model.effectiveModel).lineLimit(1)
                    }
                    .fixedSize()
                    .accessibilityIdentifier("copilot.model")
                }
                Spacer()
                if model.writing {
                    Button { Task { await model.stop() } } label: { Label { Text("Stop") } icon: { Image("ic_stop_filled") } }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderedProminent)
                        .buttonBorderShape(.circle)
                        .accessibilityIdentifier("copilot.stop")
                } else {
                    Button {
                        model.send(text)
                        text = ""
                        typing = false
                    } label: { Label { Text("Send") } icon: { Image("ic_send") } }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderedProminent)
                        .buttonBorderShape(.circle)
                        .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        .accessibilityIdentifier("copilot.send")
                }
            }
            .buttonStyle(.borderless)
        }
        .padding(10)
        .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 24))
        .frame(maxWidth: 760)
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
        .frame(maxWidth: .infinity)
        .background(Color(colours.page))
        // Words Hearth refused come back to the field.
        .onChange(of: model.returned) {
            if let r = model.returned {
                if text.isEmpty { text = r }
                model.returned = nil
            }
        }
    }
}

/// Attach: a file of Files, chosen by going through the folders (the
/// device's copy at once, Hearth's listing behind).
private struct AttachPicker: View {
    let core: any HearthProtocol
    let pick: (Int64) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            AttachFolder(core: core, path: "/", pick: pick)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                }
        }
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 480)
        #endif
    }
}

private struct AttachFolder: View {
    let core: any HearthProtocol
    let path: String
    let pick: (Int64) -> Void
    @State private var rows: [FileEntry] = []

    var body: some View {
        List(rows, id: \.path) { f in
            if f.isDir {
                NavigationLink {
                    AttachFolder(core: core, path: f.path, pick: pick)
                } label: { Label { Text(f.name) } icon: { Image("ic_folder") } }
            } else {
                Button { pick(f.id) } label: { Label { Text(f.name).lineLimit(1) } icon: { Image("ic_file") } }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("copilot.attach.\(f.name)")
            }
        }
        .navigationTitle(path == "/" ? "My files" : String(path.split(separator: "/").last ?? ""))
        .task {
            rows = read()
            _ = try? await core.refreshFolder(path: path)
            rows = read()
        }
    }

    private func read() -> [FileEntry] {
        (try? core.folderPage(path: path, sort: .byName, offset: 0, limit: 500)) ?? []
    }
}

/// Settings' Show steps: Summary, Listed, Hidden.
struct ShowStepsPicker: View {
    let model: CopilotModel

    var body: some View {
        Picker("Show steps", selection: Binding(get: { model.prefs.steps }, set: { s in Task { await model.setSteps(s) } })) {
            Text("Summary").tag(CopilotSteps.summary)
            Text("Listed").tag(CopilotSteps.listed)
            Text("Hidden").tag(CopilotSteps.hidden)
        }
        .accessibilityIdentifier("copilot.showSteps")
    }
}
