// The PDF screen's tools: the layer over the pages that takes the pen,
// highlighter, shapes and eraser (drawing the stroke wet until the core
// has it), the annotate bar, the form bar (field by field, next and
// previous), and the search panel with its hits listed as found.

import HearthCore
import HearthKit
import SwiftUI

extension PdfInk {
    var color: Color {
        let (r, g, b) = rgb
        return Color(red: Double(r) / 255, green: Double(g) / 255, blue: Double(b) / 255)
    }
}

/// Over the pages while a drawing tool is in hand: a press or a drag
/// becomes the tool's change, through the model. Other tools leave the
/// pages to the reader (scrolling, zooming, its own taps).
struct PdfToolLayer: View {
    let model: PdfModel
    let reader: PdfReader
    @State private var stroke: [CGPoint] = []

    private static let drawing: Set<PdfTool> = [.pen, .highlighter, .rectangle, .oval, .line, .arrow, .eraser]

    var body: some View {
        if Self.drawing.contains(model.tool) {
            Canvas { ctx, _ in wet(ctx) }
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 0).onChanged { stroke.append($0.location) }.onEnded { _ in finish() })
                .ignoresSafeArea(.container, edges: .bottom)
                .accessibilityIdentifier("pdf.tools")
        }
    }

    /// The stroke or shape being drawn, as it will look.
    private func wet(_ ctx: GraphicsContext) {
        guard let first = stroke.first, let last = stroke.last else { return }
        let width = PdfModel.penWidth * reader.scale
        switch model.tool {
        case .pen:
            ctx.stroke(polyline(stroke), with: .color(model.ink.color), style: StrokeStyle(lineWidth: width, lineCap: .round, lineJoin: .round))
        case .highlighter:
            ctx.stroke(polyline(stroke), with: .color(model.marker.color.opacity(0.4)), style: StrokeStyle(lineWidth: 14 * reader.scale, lineCap: .round))
        case .rectangle:
            ctx.stroke(Path(CGRect(from: first, to: last)), with: .color(model.ink.color), lineWidth: width)
        case .oval:
            ctx.stroke(Path(ellipseIn: CGRect(from: first, to: last)), with: .color(model.ink.color), lineWidth: width)
        case .line, .arrow:
            ctx.stroke(polyline([first, last]), with: .color(model.ink.color), lineWidth: width)
        default: break
        }
    }

    private func polyline(_ points: [CGPoint]) -> Path {
        Path { p in
            guard let first = points.first else { return }
            p.move(to: first)
            for q in points.dropFirst() { p.addLine(to: q) }
        }
    }

    /// The drag ended: the tool's change, on the page it began on.
    private func finish() {
        let points = stroke
        stroke = []
        guard let first = points.first, let start = reader.place(at: first) else { return }
        let page = start.page
        let onPage = points.compactMap { reader.place(at: $0) }.filter { $0.page == page }.map(\.at)
        guard let end = onPage.last else { return }
        switch model.tool {
        case .pen:
            if onPage.count > 1 { model.ink(page: page, strokes: [onPage]) }
        case .highlighter:
            Task {
                guard let a = await model.glyphAt(page: page, at: start.at), let b = await model.glyphAt(page: page, at: end) else { return }
                model.highlight(page: page, range: PdfGlyphRange(start: min(a, b), end: max(a, b) + 1))
            }
        case .rectangle, .oval, .line, .arrow:
            if let shape = shape(from: start.at, to: end) { model.shape(page: page, shape) }
        case .eraser:
            var last: PdfPoint?
            for p in onPage where last.map({ hypot($0.x - p.x, $0.y - p.y) > PdfModel.eraserReach }) ?? true {
                model.erase(page: page, at: p)
                last = p
            }
        default: break
        }
    }

    /// The shape in hand between two view-space points (none when tiny).
    private func shape(from a: PdfPoint, to b: PdfPoint) -> PdfShape? {
        guard max(abs(a.x - b.x), abs(a.y - b.y)) >= Self.minShape else { return nil }
        let rect = PdfRect(x0: min(a.x, b.x), y0: min(a.y, b.y), x1: max(a.x, b.x), y1: max(a.y, b.y))
        switch model.tool {
        case .rectangle: return .rectangle(rect: rect)
        case .oval: return .oval(rect: rect)
        case .line: return .line(from: a, to: b)
        case .arrow: return .arrow(from: a, to: b)
        default: return nil
        }
    }

    /// A shape smaller than this (points) is a slip, not a shape.
    private static let minShape = 4.0
}

extension CGRect {
    init(from a: CGPoint, to b: CGPoint) {
        self.init(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y))
    }
}

/// The annotate bar: the tools, the colour of the one in hand, undo and
/// redo, and Done.
struct PdfAnnotateBar: View {
    @Bindable var model: PdfModel
    let done: () -> Void

    var body: some View {
        VStack(spacing: 6) {
            // Delete stays visible when the last shapes scroll away.
            HStack(spacing: 4) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 4) {
                        toolButton(.pen, "ic_pen", "Pen")
                        toolButton(.highlighter, "ic_highlighter", "Highlighter")
                        toolButton(.text, "ic_pdf_textbox", "Text")
                        marks
                        toolButton(.rectangle, "ic_pdf_rectangle", "Rectangle")
                        toolButton(.oval, "ic_pdf_oval", "Oval")
                        toolButton(.line, "ic_pdf_line", "Line")
                        toolButton(.arrow, "ic_pdf_arrow", "Arrow")
                    }
                }
                toolButton(.eraser, "ic_delete", "Delete annotation")
            }
            .padding(.horizontal, 12)
            // The colours, then undo, redo and Done, always in view.
            HStack(spacing: 12) {
                if model.tool != .eraser && model.tool.mark == nil {
                    ForEach(PdfInk.allCases, id: \.self) { c in
                        let on = c == (model.tool == .highlighter ? model.marker : model.ink)
                        Button {
                            if model.tool == .highlighter { model.marker = c } else { model.ink = c }
                        } label: {
                            Circle().fill(c.color).frame(width: 26, height: 26)
                                .overlay(Circle().strokeBorder(on ? Color.accentColor : Color.secondary.opacity(0.4), lineWidth: on ? 3 : 1))
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(c.rawValue.capitalized)
                        .accessibilityIdentifier("pdf.colour.\(c.rawValue)")
                    }
                }
                Spacer(minLength: 0)
                Button { model.undo() } label: { Image("ic_undo").frame(width: 36, height: 36) }
                    .buttonStyle(.plain)
                    .disabled(!model.canUndo)
                    .accessibilityLabel("Undo")
                    .accessibilityIdentifier("pdf.undo")
                Button { model.redo() } label: { Image("ic_redo").frame(width: 36, height: 36) }
                    .buttonStyle(.plain)
                    .disabled(!model.canRedo)
                    .accessibilityLabel("Redo")
                    .accessibilityIdentifier("pdf.redo")
                // One line at every text size: at the largest it broke as
                // "Do / ne"; the colours give way first.
                Button("Done", action: done)
                    .lineLimit(1)
                    .fixedSize()
                    .layoutPriority(1)
                    .accessibilityIdentifier("pdf.annotate.done")
            }
            .padding(.horizontal, 12)
        }
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity)
        .background(.bar)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("pdf.annotate.bar")
    }

    /// A tool's icon, including its selected state and accessible name.
    private func toolButton(_ tool: PdfTool, _ icon: String, _ label: String) -> some View {
        Button { model.useTool(tool) } label: {
            Image(icon).frame(width: 40, height: 40)
                .background(model.tool == tool ? Color.accentColor.opacity(0.18) : .clear, in: Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityAddTraits(model.tool == tool ? .isSelected : [])
        .accessibilityIdentifier("pdf.tool.\(tool.rawValue)")
    }

    /// One place for printed boxes. Show the selected mark in the bar.
    private var marks: some View {
        Menu {
            markButton(.tick, "Add a tick")
            markButton(.cross, "Add a cross")
            markButton(.dot, "Add a dot")
        } label: {
            markIcon(model.tool).frame(width: 40, height: 40)
                .background(model.tool.mark != nil ? Color.accentColor.opacity(0.18) : .clear, in: Circle())
        }
        .accessibilityLabel("Tick, cross or dot")
        .accessibilityAddTraits(model.tool.mark != nil ? .isSelected : [])
        .accessibilityIdentifier("pdf.marks")
    }

    private func markButton(_ tool: PdfTool, _ label: String) -> some View {
        Button { model.useTool(tool) } label: {
            Label { Text(label) } icon: { markIcon(tool) }
        }
        .accessibilityIdentifier("pdf.tool.\(tool.rawValue)")
    }

    @ViewBuilder private func markIcon(_ tool: PdfTool) -> some View {
        switch tool {
        case .dot: Circle().fill(.primary).frame(width: 12, height: 12)
        case .cross: Image("ic_close")
        default: Image("ic_check")
        }
    }
}

/// Filling the form, a field at a time: "2 of 4 · its label", its
/// control, previous and next, Done. A value goes in through the core as
/// it is set (text when it leaves the field).
struct PdfFormBar: View {
    let model: PdfModel
    let index: Int
    @FocusState private var typing: Bool

    private var field: PdfFormField { model.fieldOrder[index] }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("\(index + 1) of \(model.fieldOrder.count) · \(label)\(field.required ? " *" : "")")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                Spacer()
                Button { move(-1) } label: { Image("ic_chevron_up") }
                    .disabled(index == 0)
                    .accessibilityLabel("Previous")
                    .accessibilityIdentifier("pdf.field.previous")
                Button { move(1) } label: { Image("ic_chevron_down") }
                    .disabled(index + 1 >= model.fieldOrder.count)
                    .accessibilityLabel("Next")
                    .accessibilityIdentifier("pdf.field.next")
                Button("Done") { model.goToField(nil) }
                    .accessibilityIdentifier("pdf.field.done")
            }
            control
        }
        .padding(12)
        .background(.bar)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("pdf.form.bar")
        .onChange(of: index, initial: true) { typing = field.kind == .text }
    }

    /// The field's name for people: its tooltip, else its own name.
    private var label: String { field.tooltip.flatMap { $0.isEmpty ? nil : $0 } ?? field.name }

    @ViewBuilder private var control: some View {
        switch field.kind {
        case .text:
            let words = Binding(get: { model.fieldText }, set: { model.editFieldText($0) })
            #if os(iOS)
            if field.multiline { box(words) } else { PdfFormLine(text: words, index: index) { move(1) } }
            #else
            box(words)
            #endif
        case .checkBox:
            Toggle(label, isOn: Binding(get: { (field.value.first ?? "Off") != "Off" }, set: { model.fill(field.name, .check(on: $0)) }))
                .accessibilityIdentifier("pdf.field.check")
        case .radio:
            let states = field.widgets.compactMap(\.onState).reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }
            HStack {
                ForEach(states, id: \.self) { s in
                    let on = field.value.first == s
                    Button { model.fill(field.name, .radio(selected: s)) } label: {
                        Text(s).padding(.horizontal, 12).padding(.vertical, 6)
                            .background(on ? Color.accentColor.opacity(0.2) : Color.secondary.opacity(0.1), in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(on ? .isSelected : [])
                    .accessibilityIdentifier("pdf.field.radio.\(s)")
                }
            }
        case .combo, .list:
            Picker(label, selection: Binding(get: { field.value.first ?? "" }, set: { model.fill(field.name, .choice(values: [$0])) })) {
                ForEach(field.options, id: \.export) { o in Text(o.label).tag(o.export) }
            }
            .accessibilityIdentifier("pdf.field.choice")
        case .pushButton, .signature:
            EmptyView()
        }
    }

    /// SwiftUI's own field: a form's box of several lines, and every text
    /// field on the Mac.
    private func box(_ words: Binding<String>) -> some View {
        TextField("", text: words, axis: field.multiline ? .vertical : .horizontal)
            .textFieldStyle(.roundedBorder)
            .focused($typing)
            .onSubmit { move(1) }
            .autocorrectionDisabled(!field.multiline)
            .accessibilityIdentifier("pdf.field.text")
    }

    private func move(_ by: Int) {
        model.goToField(index + by)
    }
}

#if os(iOS)
/// A form's single line. It holds names and numbers, none of them a
/// misspelling: iOS selects a word it takes for one whole when tapped
/// beside, and the next letter replaces it. SwiftUI's TextField can turn
/// the correction off but not that check, so this is UIKit's field.
private struct PdfFormLine: UIViewRepresentable {
    @Binding var text: String
    /// The form's field shown here: another one takes the keyboard again.
    let index: Int
    /// Return: on to the next field.
    let next: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> Line {
        let line = Line()
        line.borderStyle = .roundedRect
        line.font = .preferredFont(forTextStyle: .body)
        line.adjustsFontForContentSizeCategory = true
        line.autocorrectionType = .no
        line.spellCheckingType = .no
        line.accessibilityIdentifier = "pdf.field.text"
        line.text = text
        line.delegate = context.coordinator
        line.addTarget(context.coordinator, action: #selector(Coordinator.changed(_:)), for: .editingChanged)
        line.setContentHuggingPriority(.required, for: .vertical)
        line.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        return line
    }

    func updateUIView(_ line: Line, context: Context) {
        let moved = context.coordinator.parent.index != index
        context.coordinator.parent = self
        if line.text != text { line.text = text }
        if moved { line.becomeFirstResponder() }
    }

    /// The field, with the keyboard as soon as it is on the screen.
    final class Line: UITextField {
        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window != nil { becomeFirstResponder() }
        }
    }

    @MainActor
    final class Coordinator: NSObject, UITextFieldDelegate {
        var parent: PdfFormLine

        init(_ parent: PdfFormLine) { self.parent = parent }

        /// Each change goes to the model, which cuts it to the form's own
        /// limit: what it kept is what the field shows.
        @objc func changed(_ line: UITextField) {
            parent.text = line.text ?? ""
            if line.text != parent.text { line.text = parent.text }
        }

        func textFieldShouldReturn(_ line: UITextField) -> Bool {
            parent.next()
            return false
        }
    }
}
#endif

/// The search: its field and the hits as they are found (page and the
/// words around); a tap shows one.
struct PdfSearchPanel: View {
    let model: PdfModel
    let reader: PdfReader
    let close: () -> Void
    @State private var query = ""
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                TextField("Search", text: $query)
                    .textFieldStyle(.roundedBorder)
                    .focused($focused)
                    .onChange(of: query) { model.search(query) }
                    .accessibilityIdentifier("pdf.search.field")
                Button("Done", action: close).accessibilityIdentifier("pdf.search.close")
            }
            .padding(12)
            if !query.isEmpty {
                if model.hits.isEmpty && !model.searching {
                    Text("No matches").foregroundStyle(.secondary).padding(.bottom, 12)
                } else {
                    List(Array(model.hits.enumerated()), id: \.offset) { i, h in
                        Button {
                            model.hit = h
                            reader.go(to: Int(h.page), top: max(0, (h.quads.first?.box.y0 ?? 0) - 80))
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Page \(h.page + 1)").font(.caption).foregroundStyle(.secondary)
                                Text(h.context).lineLimit(2)
                            }
                        }
                        .listRowBackground(h == model.hit ? Color.accentColor.opacity(0.12) : nil)
                        .accessibilityIdentifier("pdf.hit.\(i)")
                    }
                    .listStyle(.plain)
                    .frame(maxHeight: 220)
                }
            }
        }
        .background(.bar)
        .onAppear { focused = true }
    }
}
