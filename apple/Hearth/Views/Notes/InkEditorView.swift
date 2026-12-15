// The drawing editor: a drawing of a note opened over the whole screen,
// drawn with the pen, the highlighter, the eraser and the lasso in
// Hearth's colours and widths (the web's lists, so every stroke shows in
// both themes everywhere). iPhone and iPad draw with PencilKit (Apple
// Pencil with its pressure and palm rejection; one finger draws, two
// scroll and zoom); the Mac draws with the pointer on the same paths the
// web draws. Saved as Hearth's ink file a moment after drawing stops and
// on Done, merged by stroke id with what others drew meanwhile.

import HearthCore
import HearthKit
import SwiftUI
#if os(iOS)
import PencilKit
import UIKit
#endif

/// A tool of the drawing editor.
enum InkTool: Hashable {
    case pen, highlighter, eraser, lasso
}

/// What the tool bar sets and the canvas draws with.
@MainActor
@Observable
final class InkToolState {
    let tools = inkTools()
    var tool: InkTool = .pen
    var pen = 0
    var highlight = 0
    /// Index into the pen's or the highlighter's widths.
    var penWidth = 1
    var highlightWidth = 1

    var colour: String { tool == .highlighter ? tools.highlighters[highlight] : tools.pens[pen] }
    var width: Double { tool == .highlighter ? tools.highlighterWidths[highlightWidth] : tools.penWidths[penWidth] }
}

struct InkEditorView: View {
    let src: String
    let session: NoteSession
    /// After a save: the note's block reads the drawing again.
    let saved: () -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colours) private var colours
    @State private var tools = InkToolState()
    @State private var model: InkEditModel?
    /// Hearth's words when it refused the save made on Done.
    @State private var failure: String?

    var body: some View {
        NavigationStack {
            Group {
                if let model {
                    canvas(model)
                } else {
                    Color(colours.page)
                }
            }
            .background(Color(colours.page))
            .safeAreaInset(edge: .bottom) { InkToolBar(state: tools).padding(.bottom, 8) }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button {
                        Task {
                            // Hearth out of reach is no failure: the core
                            // keeps the drawing and sends it later. A
                            // refusal is told before the editor goes (the
                            // core still holds what was drawn).
                            if let refused = await model?.save(now: true) {
                                failure = refused
                            } else {
                                dismiss()
                            }
                        }
                    } label: { Text("Done").bold() }
                    .accessibilityIdentifier("ink.done")
                }
                ToolbarItemGroup(placement: .primaryAction) {
                    Button { model?.undo() } label: { Image("ic_note_undo") }
                        .accessibilityLabel("Undo")
                    Button { model?.redo() } label: { Image("ic_note_redo") }
                        .accessibilityLabel("Redo")
                }
            }
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
        }
        .task {
            guard model == nil, let d = try? await session.readInk(src) else { return }
            model = InkEditModel(src: src, session: session, drawing: d, saved: saved)
        }
        .alert(failure ?? "", isPresented: Binding(get: { failure != nil }, set: { if !$0 { failure = nil } })) {
            Button("OK") { dismiss() }
                .accessibilityIdentifier("ink.failure.ok")
        }
        .accessibilityIdentifier("ink.editor")
    }

    @ViewBuilder private func canvas(_ model: InkEditModel) -> some View {
        #if os(iOS)
        PencilCanvas(model: model, tools: tools)
        #else
        PointerCanvas(model: model, tools: tools)
        #endif
    }
}

/// The drawing being edited and its saves: the strokes as Hearth's, the
/// ids added and erased since the last save, a save a moment after the
/// last change.
@MainActor
@Observable
final class InkEditModel {
    let src: String
    let session: NoteSession
    private let saved: () -> Void
    /// The drawing as the canvas holds it now.
    private(set) var drawing: InkDrawing
    /// Changed by others: the canvas draws this again (bumped each time).
    private(set) var reloaded = 0
    @ObservationIgnored var undo: () -> Void = {}
    @ObservationIgnored var redo: () -> Void = {}
    /// The ids in the file as last read or written.
    @ObservationIgnored private var savedIds: Set<String>
    @ObservationIgnored private var pendingSave: Task<Void, Never>?
    /// Changed since the last save.
    @ObservationIgnored private var dirty = false

    init(src: String, session: NoteSession, drawing: InkDrawing, saved: @escaping () -> Void) {
        self.src = src
        self.session = session
        self.drawing = drawing
        self.saved = saved
        savedIds = Set(drawing.strokes.map(\.id))
    }

    /// The canvas's strokes changed (ids kept for unchanged strokes).
    func changed(_ strokes: [InkStroke], height: Double) {
        drawing = InkDrawing(width: drawing.width, height: max(drawing.height, height), strokes: strokes)
        dirty = true
        pendingSave?.cancel()
        pendingSave = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(1500))
            guard !Task.isCancelled else { return }
            await self?.save(now: false)
        }
    }

    /// Writes the drawing, merged by id with the file; strokes others drew
    /// come back and are drawn. With Hearth out of reach the core keeps
    /// the change on the device and sends it later: that is a save too.
    /// Answers Hearth's words when it refused the write (the drawing is
    /// still dirty here and still kept by the core), nil otherwise.
    @discardableResult
    func save(now: Bool) async -> String? {
        if now { pendingSave?.cancel() }
        let ids = drawing.strokes.map(\.id)
        let added = ids.filter { !savedIds.contains($0) }
        let erased = savedIds.subtracting(ids).sorted()
        guard dirty else { return nil }
        let written: InkDrawing
        do {
            written = try await session.saveInk(src, drawing, added: added, erased: erased)
        } catch {
            return CoreErrors.message(error)
        }
        dirty = false
        savedIds = Set(written.strokes.map(\.id))
        if Set(written.strokes.map(\.id)) != Set(drawing.strokes.map(\.id)) {
            drawing = written
            reloaded += 1
        }
        saved()
        return nil
    }
}

/// The tool bar: the four tools, then the colours and widths of the pen
/// or the highlighter, in a floating capsule.
struct InkToolBar: View {
    @Bindable var state: InkToolState
    @Environment(\.colours) private var colours

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                tool(.pen, "ic_note_draw", "Pen")
                tool(.highlighter, "ic_note_highlight", "Highlighter")
                tool(.eraser, "ic_note_eraser", "Eraser")
                tool(.lasso, "ic_note_lasso", "Lasso")
                if state.tool == .pen || state.tool == .highlighter {
                    Divider().frame(height: 24).padding(.horizontal, 4)
                    let colours = state.tool == .pen ? state.tools.pens : state.tools.highlighters
                    ForEach(colours.indices, id: \.self) { i in swatch(i, colours[i]) }
                    Divider().frame(height: 24).padding(.horizontal, 4)
                    ForEach(0..<3, id: \.self) { i in widthButton(i) }
                }
            }
            .padding(.horizontal, 10)
        }
        .frame(height: 52)
        .glassEffect(.regular, in: Capsule())
        .padding(.horizontal, 12)
    }

    private func tool(_ t: InkTool, _ icon: String, _ label: String) -> some View {
        Button { state.tool = t } label: {
            HearthIcon(name: icon, size: 22)
                .frame(width: 40, height: 40)
                .background(state.tool == t ? Color(colours.fillStrong) : .clear, in: Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityAddTraits(state.tool == t ? .isSelected : [])
        .accessibilityIdentifier("ink.tool.\(label.lowercased())")
    }

    private func swatch(_ i: Int, _ hex: String) -> some View {
        let on = state.tool == .pen ? state.pen == i : state.highlight == i
        return Button {
            if state.tool == .pen { state.pen = i } else { state.highlight = i }
        } label: {
            Circle().fill(InkPaths.colour(hex))
                .frame(width: 24, height: 24)
                .padding(3)
                .overlay(Circle().stroke(on ? Color(colours.accent) : .clear, lineWidth: 2))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(hex)
    }

    private func widthButton(_ i: Int) -> some View {
        let on = state.tool == .pen ? state.penWidth == i : state.highlightWidth == i
        return Button {
            if state.tool == .pen { state.penWidth = i } else { state.highlightWidth = i }
        } label: {
            Circle().fill(Color(colours.text))
                .frame(width: CGFloat(6 + i * 5), height: CGFloat(6 + i * 5))
                .frame(width: 34, height: 34)
                .background(on ? Color(colours.fillStrong) : .clear, in: Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(["Thin", "Medium", "Thick"][i])
    }
}

#if os(iOS)
/// PencilKit's canvas over a drawing, in the drawing's units (zoomed to
/// fit the screen's width).
struct PencilCanvas: UIViewRepresentable {
    let model: InkEditModel
    let tools: InkToolState

    func makeUIView(context: Context) -> PKCanvasView {
        let c = PKCanvasView()
        c.drawingPolicy = .anyInput
        c.backgroundColor = .clear
        c.isOpaque = false
        c.delegate = context.coordinator
        c.alwaysBounceVertical = true
        c.accessibilityIdentifier = "ink.canvas"
        context.coordinator.canvas = c
        context.coordinator.load(model.drawing)
        model.undo = { [weak c] in c?.undoManager?.undo() }
        model.redo = { [weak c] in c?.undoManager?.redo() }
        return c
    }

    func updateUIView(_ c: PKCanvasView, context: Context) {
        c.tool = context.coordinator.tool(tools)
        if context.coordinator.shownReload != model.reloaded {
            context.coordinator.shownReload = model.reloaded
            context.coordinator.load(model.drawing)
        }
        context.coordinator.fit()
    }

    func makeCoordinator() -> Coordinator { Coordinator(model: model) }

    @MainActor
    final class Coordinator: NSObject, PKCanvasViewDelegate {
        let model: InkEditModel
        weak var canvas: PKCanvasView?
        var shownReload = 0
        private var book = InkBook(mint: { inkStrokeId() })
        private var loading = false
        private let tools = inkTools()

        init(model: InkEditModel) {
            self.model = model
        }

        func tool(_ t: InkToolState) -> PKTool {
            switch t.tool {
            case .pen: PKInkingTool(.pen, color: Self.ui(t.colour), width: CGFloat(t.width))
            case .highlighter: PKInkingTool(.marker, color: Self.ui(t.colour), width: CGFloat(t.width))
            case .eraser: PKEraserTool(.vector)
            case .lasso: PKLassoTool()
            }
        }

        /// The canvas sized to the drawing and zoomed to the width.
        func fit() {
            guard let c = canvas, c.bounds.width > 0 else { return }
            let d = model.drawing
            let scale = c.bounds.width / CGFloat(d.width)
            c.minimumZoomScale = scale
            c.maximumZoomScale = scale * 4
            if c.zoomScale < scale { c.zoomScale = scale }
            c.contentSize = CGSize(width: CGFloat(d.width) * c.zoomScale,
                                   height: max(CGFloat(d.height) * c.zoomScale, c.bounds.height))
        }

        /// Hearth's strokes drawn on the canvas.
        func load(_ d: InkDrawing) {
            loading = true
            var pk: [PKStroke] = []
            var known: [(id: String, stroke: CanvasStroke)] = []
            for s in d.strokes where !s.points.isEmpty {
                var stroke = Self.stroke(s)
                stroke.randomSeed = InkBook.key(of: s.id)
                pk.append(stroke)
                known.append((s.id, Self.identity(stroke)))
            }
            book.loaded(known)
            canvas?.drawing = PKDrawing(strokes: pk)
            loading = false
        }

        func canvasViewDrawingDidChange(_ c: PKCanvasView) {
            guard !loading else { return }
            let pk = c.drawing.strokes
            let ids = book.ids(for: pk.map(Self.identity))
            let strokes = zip(pk, ids).map { Self.hearth($0, id: $1, tools: tools) }
            let bottom = c.drawing.bounds.isNull ? 0 : Double(c.drawing.bounds.maxY)
            model.changed(strokes, height: InkUnits.grownHeight(model.drawing.height, bottom: bottom))
            fit()
        }

        /// A stroke's identity for the book: its seed, and its shape.
        static func identity(_ s: PKStroke) -> CanvasStroke {
            var h = Hasher()
            h.combine(s.path.count)
            if let f = s.path.first { h.combine(f.location.x); h.combine(f.location.y) }
            if let l = s.path.last { h.combine(l.location.x); h.combine(l.location.y) }
            h.combine(s.transform.tx)
            h.combine(s.transform.ty)
            h.combine(s.transform.a)
            h.combine(s.ink.inkType.rawValue)
            return CanvasStroke(key: s.randomSeed, fingerprint: h.finalize())
        }

        /// A stroke of Hearth's as PencilKit's: a finger's (0.5 throughout)
        /// keeps one force, a pen's force follows its pressure.
        static func stroke(_ s: InkStroke) -> PKStroke {
            let finger = s.points.allSatisfy { $0.pressure == InkUnits.fingerPressure }
            let points = s.points.enumerated().map { i, p in
                let size = CGFloat(s.width) * (finger ? 1 : 0.6 + 0.8 * CGFloat(p.pressure))
                return PKStrokePoint(location: CGPoint(x: p.x, y: p.y), timeOffset: TimeInterval(i) * 0.012,
                                     size: CGSize(width: size, height: size), opacity: 1,
                                     force: finger ? 1 : CGFloat(p.pressure) * 4.1667, azimuth: 0, altitude: .pi / 2)
            }
            let ink = PKInk(s.highlighter ? .marker : .pen, color: ui(s.color))
            return PKStroke(ink: ink, path: PKStrokePath(controlPoints: points, creationDate: Date()))
        }

        /// PencilKit's stroke as Hearth's: points in units (moved by the
        /// lasso when it was), the width and colour snapped to the tools'
        /// lists, a finger's pressure 0.5 throughout.
        static func hearth(_ s: PKStroke, id: String, tools: InkTools) -> InkStroke {
            let hl = s.ink.inkType == .marker
            let pts = Array(s.path)
            let finger = Set(pts.map(\.force)).count <= 1
            let points = pts.map { p -> InkPoint in
                let at = p.location.applying(s.transform)
                return InkPoint(x: (at.x * 10).rounded() / 10, y: (at.y * 10).rounded() / 10,
                                pressure: finger ? InkUnits.fingerPressure : InkUnits.pressure(force: Double(p.force)))
            }
            let sizes = pts.map { Double($0.size.width) }.sorted()
            let size = sizes.isEmpty ? 3 : sizes[sizes.count / 2]
            let widths = hl ? tools.highlighterWidths : tools.penWidths
            let width = widths.min { abs($0 - size) < abs($1 - size) } ?? size
            let palette = hl ? tools.highlighters : tools.pens
            let colour = nearest(rgb(s.ink.color), in: palette)
            return InkStroke(id: id, color: colour, width: width, highlighter: hl, points: points)
        }

        static func ui(_ hex: String) -> UIColor {
            UIColor(InkPaths.colour(hex))
        }

        static func rgb(_ c: UIColor) -> (Double, Double, Double) {
            var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
            c.resolvedColor(with: UITraitCollection(userInterfaceStyle: .light)).getRed(&r, green: &g, blue: &b, alpha: &a)
            return (Double(r), Double(g), Double(b))
        }

        /// The palette's colour closest to one drawn (PencilKit hands colours
        /// back in its own colour space).
        static func nearest(_ c: (Double, Double, Double), in palette: [String]) -> String {
            func rgb(_ h: String) -> (Double, Double, Double) {
                let v = UInt32(h.dropFirst(), radix: 16) ?? 0
                return (Double(v >> 16 & 0xff) / 255, Double(v >> 8 & 0xff) / 255, Double(v & 0xff) / 255)
            }
            return palette.min { a, b in
                let x = rgb(a), y = rgb(b)
                let dx = pow(x.0 - c.0, 2) + pow(x.1 - c.1, 2) + pow(x.2 - c.2, 2)
                let dy = pow(y.0 - c.0, 2) + pow(y.1 - c.1, 2) + pow(y.2 - c.2, 2)
                return dx < dy
            } ?? palette.first ?? "#1d1d1f"
        }
    }
}
#else
/// The Mac's canvas: strokes drawn with the pointer (pressure 0.5, as the
/// web's mouse) and shown with the web's outlines; the eraser takes whole
/// strokes it touches; undo and redo walk the changes.
struct PointerCanvas: View {
    let model: InkEditModel
    let tools: InkToolState
    @State private var paths = InkPaths()
    @State private var live: [InkPoint] = []
    @State private var history: [[InkStroke]] = []
    @State private var future: [[InkStroke]] = []
    @Environment(\.colorScheme) private var scheme
    @Environment(\.colours) private var colours

    var body: some View {
        GeometryReader { geo in
            let d = model.drawing
            let scale = min(1, geo.size.width / CGFloat(d.width))
            ScrollView {
                Canvas { context, _ in
                    paths.draw(d.strokes, scale: scale, in: &context, dark: scheme == .dark, text: Color(colours.text))
                    if live.count > 1 {
                        let s = InkStroke(id: "live", color: tools.colour, width: tools.width,
                                          highlighter: tools.tool == .highlighter, points: live)
                        let p = InkPaths.outline(inkOutline(stroke: s, live: true))
                        context.fill(p, with: .color(InkPaths.colour(s.color).opacity(s.highlighter ? 0.35 : 1)))
                    }
                }
                .frame(width: CGFloat(d.width) * scale, height: CGFloat(d.height) * scale)
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 0).onChanged { g in
                    let p = InkPoint(x: Double(g.location.x / scale), y: Double(g.location.y / scale), pressure: InkUnits.fingerPressure)
                    if tools.tool == .eraser { erase(at: g.location, scale: scale) } else { live.append(p) }
                }.onEnded { _ in finish() })
            }
            .onAppear {
                model.undo = { step(back: true) }
                model.redo = { step(back: false) }
            }
        }
        .accessibilityIdentifier("ink.canvas")
    }

    private func finish() {
        defer { live = [] }
        guard tools.tool == .pen || tools.tool == .highlighter, live.count > 1 else { return }
        let s = InkStroke(id: inkStrokeId(), color: tools.colour, width: tools.width,
                          highlighter: tools.tool == .highlighter, points: live)
        commit(model.drawing.strokes + [s])
    }

    private func erase(at p: CGPoint, scale: CGFloat) {
        let u = CGPoint(x: p.x / scale, y: p.y / scale)
        let left = model.drawing.strokes.filter { !paths.path($0).contains(u) }
        if left.count != model.drawing.strokes.count { commit(left) }
    }

    private func commit(_ strokes: [InkStroke]) {
        history.append(model.drawing.strokes)
        future = []
        let bottom = strokes.flatMap(\.points).map(\.y).max() ?? 0
        model.changed(strokes, height: InkUnits.grownHeight(model.drawing.height, bottom: bottom))
    }

    private func step(back: Bool) {
        if back, let prev = history.popLast() {
            future.append(model.drawing.strokes)
            model.changed(prev, height: model.drawing.height)
        } else if !back, let next = future.popLast() {
            history.append(model.drawing.strokes)
            model.changed(next, height: model.drawing.height)
        }
    }
}
#endif
