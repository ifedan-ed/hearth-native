// One turn of a chat as the web draws it (Thread.tsx): the question with
// its files, Copy question, Edit (in place) and the arrows between its
// versions; under it the answer's parts as Show steps says, a note when
// it was stopped or failed, Continue, and the answer's tools: the arrows
// between its answers, Copy answer (with its sources), Read aloud, Save
// as, Answer again, Answer with another model, Branch from here, Summary
// and the model that answered.

import HearthCore
import HearthKit
import SwiftUI

struct TurnView: View {
    let model: CopilotModel
    let aloud: CopilotAloud
    let turn: CopilotTurn
    let isLast: Bool
    let link: (String) -> Void
    @Environment(\.colours) private var colours
    /// A citation tapped: its source in a small sheet, with Open.
    @State private var source: CopilotSource?

    var body: some View {
        let steps = model.prefs.steps
        VStack(alignment: .leading, spacing: 12) {
            if model.editing == turn.key {
                EditQuestion(text: turn.question) { model.editing = nil } send: { text in
                    model.edit(turn.key, text)
                }
            } else {
                question
            }
            ForEach(Array(turn.parts.enumerated()), id: \.offset) { _, p in part(p, steps) }
            // The live line at the turn's foot, as the web draws it: coming
            // and going above the answer (a step between its words), it
            // moved the words a person was reading.
            if turn.live, let working = turn.working {
                switch steps {
                case .hidden: if !answered { Dots() }
                case .summary: WorkingLine(label: working) { model.summary = turn.key }
                case .listed: EmptyView()
                }
            }
            if !turn.error.isEmpty {
                Text(turn.error).font(.subheadline).foregroundStyle(Color(colours.danger))
                    .accessibilityIdentifier("copilot.error")
            }
            if !turn.live {
                if turn.stopped {
                    Text("Stopped").font(.subheadline).foregroundStyle(Color(colours.muted))
                        .accessibilityIdentifier("copilot.stopped")
                } else if !turn.failed.isEmpty {
                    Text(turn.failed).font(.subheadline).foregroundStyle(Color(colours.danger))
                }
                if turn.unfinished, isLast, !model.writing {
                    Button("Continue") { model.goOn(turn.key) }
                        .buttonStyle(.bordered)
                        .accessibilityIdentifier("copilot.goOn")
                }
                AnswerTools(model: model, aloud: aloud, turn: turn, isLast: isLast, steps: steps)
            }
        }
        .padding(model.branching == turn.key ? 8 : 0)
        .overlay {
            if model.branching == turn.key {
                RoundedRectangle(cornerRadius: 16).strokeBorder(Color.accentColor, lineWidth: 2)
            }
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
            if !turn.attachments.isEmpty {
                Attached(model: model, files: turn.attachments)
            }
            questionText
                .padding(.horizontal, 16).padding(.vertical, 10)
                .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 20))
            HStack(spacing: 4) {
                if let v = turn.versions {
                    Arrows(label: "Version", position: v) { id in Task { await model.show(message: id) } }
                        .accessibilityIdentifier("copilot.versions")
                }
                Button { Clipboard.copy(turn.question) } label: {
                    Label { Text("Copy question") } icon: { ToolIcon("ic_copy") }
                }
                .accessibilityIdentifier("copilot.copyQuestion")
                if !turn.live, !model.writing, turn.key > 0 {
                    Button { model.editing = turn.key } label: { Label { Text("Edit") } icon: { ToolIcon("ic_edit") } }
                        .accessibilityIdentifier("copilot.edit")
                }
            }
            .labelStyle(.iconOnly)
            .buttonStyle(.borderless)
            .foregroundStyle(Color(colours.muted))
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
            ProposalCardView(proposal: proposal, enabled: !model.writing, link: link) { yes in
                model.decide(turn.key, action: proposal.id, yes: yes)
            }
        }
    }
}

/// A question's files: pictures as small previews, documents by name.
private struct Attached: View {
    let model: CopilotModel
    let files: [CopilotAttachment]

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(files, id: \.id) { f in
                    if f.kind == "picture" {
                        AttachedPicture(model: model, file: f)
                    } else {
                        Label { Text(f.name).lineLimit(1) } icon: { Image("ic_file") }
                            .font(.caption)
                            .padding(.horizontal, 10).padding(.vertical, 6)
                            .background(.quaternary, in: Capsule())
                    }
                }
            }
        }
        .defaultScrollAnchor(.trailing)
        .accessibilityIdentifier("copilot.attached")
    }
}

/// An attached picture's preview; a tap shows it larger.
private struct AttachedPicture: View {
    let model: CopilotModel
    let file: CopilotAttachment
    @State private var path: String?
    @State private var big = false

    var body: some View {
        Button { big = true } label: {
            Group {
                if let path, let image = PlatformImage(contentsOfFile: path) {
                    platformPicture(image).resizable().scaledToFill()
                } else {
                    Color.secondary.opacity(0.15)
                }
            }
            .frame(width: 88, height: 88)
            .clipShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(file.name)
        .task(id: file.id) { path = await model.preview(file.id, side: 256) }
        .sheet(isPresented: $big) {
            AttachedLarge(model: model, file: file)
        }
    }
}

/// An attached picture larger (its biggest preview).
private struct AttachedLarge: View {
    let model: CopilotModel
    let file: CopilotAttachment
    @State private var path: String?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Group {
                if let path, let image = PlatformImage(contentsOfFile: path) {
                    platformPicture(image).resizable().scaledToFit()
                } else {
                    ProgressView()
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .navigationTitle(file.name)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
        }
        .task { path = await model.preview(file.id, side: 1024) }
    }
}

/// "‹ 2 / 3 ›": moves between a question's versions or an answer's.
struct Arrows: View {
    let label: String
    let position: CopilotPosition
    let go: (Int64) -> Void

    var body: some View {
        HStack(spacing: 2) {
            Button { go(position.prev) } label: {
                Label { Text("Previous \(label.lowercased())") } icon: { ToolIcon("ic_chevron_left") }
            }
            .disabled(position.prev == 0)
            .accessibilityIdentifier("copilot.\(label.lowercased()).previous")
            Text("\(position.at) / \(position.of)").font(.footnote.monospacedDigit())
                .accessibilityHidden(true)
            Button { go(position.next) } label: {
                Label { Text("Next \(label.lowercased())") } icon: { ToolIcon("ic_chevron_right") }
            }
            .disabled(position.next == 0)
            .accessibilityIdentifier("copilot.\(label.lowercased()).next")
        }
        .labelStyle(.iconOnly)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(label) \(position.at) of \(position.of)")
    }
}

/// The question edited in place: its words, Cancel and Send.
private struct EditQuestion: View {
    @State var text: String
    let cancel: () -> Void
    let send: (String) -> Void
    @FocusState private var focused: Bool
    @Environment(\.colours) private var colours

    #if os(iOS)
    @Environment(\.dynamicTypeSize) private var typeSize
    #endif

    var body: some View {
        #if os(iOS)
        // The keyboard brings the field into view. Put its actions beside
        // it so a large type size cannot leave them under the keyboard.
        let layout = AnyLayout(HStackLayout(spacing: 8))
        let lines = typeSize.isAccessibilitySize ? 4 : 8
        #else
        let layout = AnyLayout(VStackLayout(alignment: .trailing, spacing: 8))
        let lines = 8
        #endif
        layout {
            TextField("Question", text: $text, axis: .vertical)
                .lineLimit(1...lines)
                .textFieldStyle(.plain)
                .focused($focused)
                .padding(12)
                .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 16))
                .accessibilityIdentifier("copilot.edit.field")
            HStack {
                Button(action: cancel) { Label { Text("Cancel") } icon: { Image("ic_close") } }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("copilot.edit.cancel")
                Button { send(text) } label: { Label { Text("Send") } icon: { Image("ic_send") } }
                    .buttonStyle(.borderedProminent)
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .accessibilityIdentifier("copilot.edit.send")
            }
            #if os(iOS)
            .labelStyle(.iconOnly)
            .buttonBorderShape(.circle)
            .controlSize(.large)
            .fixedSize()
            #else
            .labelStyle(.titleOnly)
            #endif
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .onAppear { focused = true }
    }
}

/// The answer's tools, once it is done.
private struct AnswerTools: View {
    let model: CopilotModel
    let aloud: CopilotAloud
    let turn: CopilotTurn
    let isLast: Bool
    let steps: CopilotSteps
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    private func answerArrows(_ p: CopilotPosition, _ idle: Bool) -> some View {
        Arrows(label: "Answer", position: p) { run in Task { await model.show(run: run) } }
            .disabled(!idle)
            .accessibilityIdentifier("copilot.answers")
    }

    private var summaryButton: some View {
        Button("Summary") { model.summary = turn.key }
            .fixedSize()
            .accessibilityIdentifier("copilot.summary.open")
    }

    /// The answer's words, and its sources (Copy, Read aloud).
    private var answer: (id: String, text: String, cited: [CopilotSource]) {
        var id = ""
        var texts: [String] = []
        var cited: [CopilotSource] = []
        for p in turn.parts {
            if case .answer(let i, _, let c, let t) = p {
                if id.isEmpty { id = i }
                texts.append(t)
                cited += c
            }
        }
        return (id, texts.joined(separator: "\n\n"), cited)
    }

    var body: some View {
        let a = answer
        let idle = !model.writing
        // At the accessibility text sizes the arrows and Summary take rows
        // of their own: in one row the icons shrank and Summary broke.
        let large = typeSize.isAccessibilitySize
        let summary = steps != .hidden && !turn.summary.isEmpty
        VStack(alignment: .leading, spacing: 2) {
            if large, let p = turn.answers { answerArrows(p, idle) }
            HStack(spacing: 4) {
                if !large, let p = turn.answers { answerArrows(p, idle) }
                if !a.text.isEmpty {
                    Button { Clipboard.copy(model.copyText(a.text, cited: a.cited)) } label: {
                        Label { Text("Copy answer") } icon: { ToolIcon("ic_copy") }
                    }
                    .labelStyle(.iconOnly)
                    .accessibilityIdentifier("copilot.copy")
                    Button { aloud.toggle(id: a.id, text: a.text) } label: {
                        Label { Text(aloud.reading == a.id ? "Stop reading" : "Read aloud") } icon: {
                            ToolIcon(aloud.reading == a.id ? "ic_stop" : "ic_read_aloud")
                        }
                    }
                    .labelStyle(.iconOnly)
                    .accessibilityIdentifier("copilot.aloud")
                }
                if idle, turn.key > 0 {
                    Button { model.again(turn.key) } label: { Label { Text("Answer again") } icon: { ToolIcon("ic_again") } }
                        .labelStyle(.iconOnly)
                        .accessibilityIdentifier("copilot.again")
                }
                if summary, !large { summaryButton }
                more(a.text)
            }
            if summary, large { summaryButton }
            if !turn.model.isEmpty {
                Text(turn.model).font(.caption).foregroundStyle(Color(colours.muted))
                    .accessibilityIdentifier("copilot.modelUsed")
            }
        }
        .buttonStyle(.borderless)
        .foregroundStyle(Color(colours.muted))
    }

    /// The rest of the tools in a menu: Save as, Answer with another model,
    /// Branch from here, Summary (when Show steps hides it).
    @ViewBuilder private func more(_ text: String) -> some View {
        let idle = !model.writing
        Menu {
            if !text.isEmpty, turn.run > 0 {
                Menu {
                    ForEach(SaveFormat.all, id: \.format) { f in
                        Button(f.label) { Task { _ = await model.saveAnswer(run: turn.run, format: f.format) } }
                    }
                } label: { Label { Text("Save as") } icon: { Image("ic_save") } }
            }
            if idle, turn.key > 0, model.prefs.models.count > 1 {
                Menu {
                    ForEach(model.prefs.models, id: \.name) { m in
                        Button(m.name) { model.again(turn.key, model: m.name) }
                    }
                } label: { Label { Text("Answer with another model") } icon: { Image("ic_copilot") } }
            }
            if idle, !isLast, turn.key > 0 {
                Button { model.branch(from: turn.key) } label: {
                    Label { Text("Branch from here") } icon: { Image("ic_branch") }
                }
                .accessibilityIdentifier("copilot.branch")
            }
            if steps == .hidden, !turn.summary.isEmpty {
                Button("Summary") { model.summary = turn.key }
            }
        } label: {
            Label { Text("More") } icon: { ToolIcon("ic_more_horizontal") }
        }
        .labelStyle(.iconOnly)
        .accessibilityIdentifier("copilot.more")
    }
}

/// The formats an answer is saved in (the web's SaveAs.tsx).
enum SaveFormat {
    struct Choice {
        let format: String
        let label: String
    }

    static let all = [
        Choice(format: "md", label: "Markdown"),
        Choice(format: "pdf", label: "PDF"),
        Choice(format: "docx", label: "Word document"),
        Choice(format: "pptx", label: "PowerPoint"),
        Choice(format: "xlsx", label: "Excel"),
    ]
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

/// The system's pasteboard.
enum Clipboard {
    static func copy(_ text: String) {
        #if os(iOS)
        UIPasteboard.general.string = text
        #else
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        #endif
    }
}

/// A picture of the platform's kind as SwiftUI's.
func platformPicture(_ image: PlatformImage) -> Image {
    #if os(iOS)
    Image(uiImage: image)
    #else
    Image(nsImage: image)
    #endif
}

/// A turn's tool icon at a size that follows the text size (an asset's
/// own 24 points stayed small beside the largest text).
struct ToolIcon: View {
    let name: String
    @ScaledMetric(relativeTo: .body) private var side: CGFloat = 20

    init(_ name: String) {
        self.name = name
    }

    var body: some View {
        Image(name).resizable().scaledToFit().frame(width: side, height: side)
    }
}
