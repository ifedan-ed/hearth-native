// The call's whiteboard (Hearth's call/Board.tsx; the core's board.rs) over
// the whole screen: the way back to the call, who speaks and the
// microphone at the top, the drawing as the web draws it with Excalidraw,
// and the web's tools at the foot. One finger draws, two move and zoom. No
// video is drawn meanwhile, so LiveKit's adaptive stream has none sent to
// this phone; the sound goes on.

import HearthCore
import HearthKit
import SwiftUI
import TalkKit
import UIKit

struct BoardScreen<Banner: View>: View {
    let call: CallModel
    /// The phone's own look: the call's screen is always dark.
    let scheme: ColorScheme
    /// A host's broadcast, over the drawing.
    @ViewBuilder let banner: Banner
    @State private var words = ""
    private var board: BoardModel { call.board }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                tool("ic_chevron_back", "Back to the call", id: "board.back") { board.close() }
                Text(status)
                    .font(.headline)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityIdentifier("board.status")
                tool(call.muted ? "ic_mic_off" : "ic_mic_on", "Mute", on: call.muted, id: "board.mute") { Task { await call.toggleMuted() } }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            BoardDrawing(board: board, dark: scheme == .dark)
                .overlay(alignment: .top) { banner.padding(.horizontal, 16).padding(.top, 8) }
            tools
        }
        .foregroundStyle(Color(.label))
        .background(Color(.systemBackground).ignoresSafeArea())
        .environment(\.colorScheme, scheme)
        .alert("Text", isPresented: Binding(get: { board.writing != nil }, set: { if !$0 { board.write("") } })) {
            TextField("Text", text: $words).accessibilityIdentifier("board.words")
            Button("Cancel", role: .cancel) { words = "" }
            Button("Done") {
                board.write(words)
                words = ""
            }
        }
        .onDisappear { board.up() }
    }

    /// Who speaks; what stands in the call's way or how the Save went
    /// before that.
    private var status: String {
        if let said = board.said { return said }
        if call.onHold { return "On hold" }
        if call.reconnecting { return "Reconnecting…" }
        let speaking = call.people.filter(\.speaking).map(\.name)
        return speaking.isEmpty ? call.title : speaking.joined(separator: ", ")
    }

    /// The pen, the shapes behind one button, words, the eraser; the
    /// colour; Save.
    private var tools: some View {
        HStack(spacing: 0) {
            choice(.pen, "ic_edit", "Pen")
            Spacer()
            Menu {
                ForEach(BoardTool.shapes, id: \.self) { shape in
                    Button { board.tool = shape } label: { Label { Text(Self.name(shape)) } icon: { Image("ic_shape_\(shape.rawValue)") } }
                        .accessibilityIdentifier("board.\(shape.rawValue)")
                }
            } label: {
                let shape = BoardTool.shapes.contains(board.tool) ? board.tool : nil
                face(shape.map { "ic_shape_\($0.rawValue)" } ?? "ic_shapes", on: shape != nil)
            }
            .accessibilityLabel("Shapes")
            .accessibilityIdentifier("board.shapes")
            Spacer()
            choice(.text, "ic_text_words", "Text")
            Spacer()
            choice(.eraser, "ic_eraser", "Eraser")
            Spacer()
            Menu {
                Picker("Colour", selection: Binding(get: { board.colour }, set: { board.colour = $0 })) {
                    ForEach(Array(zip(BoardModel.colours, ["Black", "Red", "Green", "Blue", "Orange"])), id: \.0) { colour, name in
                        Label { Text(name) } icon: { swatch(colour) }.tag(colour)
                    }
                }
            } label: {
                Circle().fill(shown(board.colour)).frame(width: 24, height: 24).frame(width: 44, height: 44).contentShape(Rectangle())
            }
            .accessibilityLabel("Colour")
            .accessibilityIdentifier("board.colour")
            Spacer()
            tool("ic_save", "Save to the chat", id: "board.save") { Task { await board.save(boardPicture) } }
                .disabled(board.saving || board.scene?.shapes.isEmpty != false)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 6)
    }

    private static func name(_ shape: BoardTool) -> String {
        switch shape {
        case .rectangle: "Rectangle"
        case .ellipse: "Ellipse"
        case .diamond: "Diamond"
        case .line: "Line"
        default: "Arrow"
        }
    }

    /// A colour as it is drawn on this board.
    private func shown(_ hex: String) -> Color { colour(scheme == .dark ? boardDark(colour: hex) : hex) ?? .primary }

    /// A colour in the menu, which would draw any other picture in its own.
    private func swatch(_ hex: String) -> Image {
        Image(uiImage: UIGraphicsImageRenderer(size: CGSize(width: 24, height: 24)).image { c in
            UIColor(shown(hex)).setFill()
            c.cgContext.fillEllipse(in: c.format.bounds)
        }.withRenderingMode(.alwaysOriginal))
    }

    private func choice(_ which: BoardTool, _ icon: String, _ label: String) -> some View {
        tool(icon, label, on: board.tool == which, id: "board.\(label.lowercased())") { board.tool = which }
    }

    private func tool(_ icon: String, _ label: String, on: Bool = false, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { face(icon, on: on) }
            .buttonStyle(.plain)
            .accessibilityLabel(label)
            .accessibilityAddTraits(on ? .isSelected : [])
            .accessibilityIdentifier(id)
    }

    private func face(_ icon: String, on: Bool) -> some View {
        HearthIcon(name: icon, size: 24)
            .frame(width: 44, height: 44)
            .background(on ? Color(.secondarySystemFill) : .clear, in: Circle())
            .contentShape(Circle())
    }
}

/// Where the board lies on the screen: `scale` points to one of its units,
/// its origin at `offset`.
struct BoardPlace: Equatable {
    var scale: CGFloat = 1
    var offset: CGPoint = .zero

    func board(_ p: CGPoint) -> BoardPoint { BoardPoint(x: (p.x - offset.x) / scale, y: (p.y - offset.y) / scale) }
    func screen(_ p: BoardPoint) -> CGPoint { CGPoint(x: p.x * scale + offset.x, y: p.y * scale + offset.y) }

    /// Moved with two fingers, `from` to `to` between them, `zoom` further
    /// apart; the web's furthest and nearest (Excalidraw's zoom).
    func moved(from: CGPoint, to: CGPoint, zoom: CGFloat) -> BoardPlace {
        let k = min(max(scale * zoom, 0.1), 30)
        return BoardPlace(scale: k, offset: CGPoint(x: to.x - (from.x - offset.x) * k / scale, y: to.y - (from.y - offset.y) * k / scale))
    }

    /// The whole drawing in `size`, never larger than it is; an empty board
    /// from its origin.
    static func whole(_ scene: BoardScene?, in size: CGSize) -> BoardPlace {
        guard let scene, !scene.shapes.isEmpty else { return BoardPlace() }
        let w = max(scene.maxX - scene.minX, 1), h = max(scene.maxY - scene.minY, 1)
        let k = max(min((size.width - 32) / w, (size.height - 32) / h, 1), 0.1)
        return BoardPlace(scale: k, offset: CGPoint(x: (size.width - w * k) / 2 - scene.minX * k, y: (size.height - h * k) / 2 - scene.minY * k))
    }
}

/// The drawing, and the fingers on it.
private struct BoardDrawing: View {
    let board: BoardModel
    let dark: Bool
    @State private var place = BoardPlace()
    @State private var size = CGSize.zero
    /// The whole drawing shows until the person draws or moves it: from
    /// then on it stays where they have it, whatever others draw.
    @State private var touched = false
    /// Half the eraser's width on the screen.
    private let eraser: CGFloat = 10

    var body: some View {
        let count = board.scene?.shapes.count ?? 0
        Canvas { ctx, _ in
            draw(board.scene?.shapes ?? [], in: ctx, at: place, dark: dark)
            if let drawing = board.drawing { draw([drawing], in: ctx, at: place, dark: dark) }
        }
        // White as the web's, and its dark board (the core's `dark`).
        .background(dark ? Color(white: 18.0 / 255) : .white)
        .clipped()
        .overlay {
            BoardTouches(
                down: { touched = true; board.down(place.board($0)) },
                move: { board.move($0.map(place.board), reach: eraser / place.scale) },
                up: { board.up(reach: eraser / place.scale) },
                cancel: { board.cancel() },
                pinch: { place = place.moved(from: $0, to: $1, zoom: $2) })
        }
        .onGeometryChange(for: CGSize.self) { $0.size } action: { size = $0; fit() }
        .onChange(of: board.scene, initial: true) { fit() }
        .accessibilityElement()
        .accessibilityLabel("Whiteboard")
        .accessibilityValue(count == 1 ? "1 shape" : "\(count) shapes")
        .accessibilityIdentifier("call.board")
    }

    private func fit() {
        if !touched && size != .zero { place = .whole(board.scene, in: size) }
    }
}

/// One finger draws, two move and zoom: SwiftUI's gestures do not say how
/// many fingers are down.
private struct BoardTouches: UIViewRepresentable {
    let down: (CGPoint) -> Void
    let move: ([CGPoint]) -> Void
    let up: () -> Void
    let cancel: () -> Void
    let pinch: (_ from: CGPoint, _ to: CGPoint, _ zoom: CGFloat) -> Void

    func makeUIView(context: Context) -> Pad {
        let pad = Pad()
        pad.isMultipleTouchEnabled = true
        pad.backgroundColor = .clear
        pad.fingers = self
        return pad
    }

    func updateUIView(_ pad: Pad, context: Context) { pad.fingers = self }

    final class Pad: UIView {
        var fingers: BoardTouches?
        private var held: [UITouch] = []
        /// Two fingers came down: nothing is drawn until all are up.
        private var two = false

        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
            let first = held.isEmpty
            held += touches
            if held.count > 1 {
                if !first && !two { fingers?.cancel() }
                two = true
            } else if let touch = held.first {
                fingers?.down(touch.location(in: self))
            }
        }

        override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
            if two {
                guard held.count > 1 else { return }
                let (a, b) = (held[0], held[1])
                let was = (a.previousLocation(in: self), b.previousLocation(in: self)), now = (a.location(in: self), b.location(in: self))
                let apart = { (p: (CGPoint, CGPoint)) in hypot(p.0.x - p.1.x, p.0.y - p.1.y) }
                let middle = { (p: (CGPoint, CGPoint)) in CGPoint(x: (p.0.x + p.1.x) / 2, y: (p.0.y + p.1.y) / 2) }
                fingers?.pinch(middle(was), middle(now), apart(was) > 0 ? apart(now) / apart(was) : 1)
            } else if let touch = held.first, touches.contains(touch) {
                fingers?.move((event?.coalescedTouches(for: touch) ?? [touch]).map { $0.location(in: self) })
            }
        }

        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { lifted(touches) }
        /// The system took the touch (a call, the app switcher): what was
        /// drawn stays.
        override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { lifted(touches) }

        private func lifted(_ touches: Set<UITouch>) {
            held.removeAll { touches.contains($0) }
            guard held.isEmpty else { return }
            if !two { fingers?.up() }
            two = false
        }
    }
}

/// Draws shapes of the board, in the dark board's colours when `dark`.
private func draw(_ shapes: [BoardShape], in ctx: GraphicsContext, at place: BoardPlace, dark: Bool) {
    let k = place.scale
    func path(_ points: [BoardPoint]) -> Path {
        Path { p in
            for (i, point) in points.enumerated() {
                if i == 0 { p.move(to: place.screen(point)) } else { p.addLine(to: place.screen(point)) }
            }
        }
    }
    for s in shapes {
        let rect = CGRect(origin: place.screen(BoardPoint(x: s.x, y: s.y)), size: CGSize(width: s.width * k, height: s.height * k))
        var c = ctx
        if s.angle != 0 {
            c.translateBy(x: rect.midX, y: rect.midY)
            c.rotate(by: .radians(s.angle))
            c.translateBy(x: -rect.midX, y: -rect.midY)
        }
        let stroke = colour(dark ? s.strokeDark : s.stroke) ?? (dark ? .white : .black)
        let line = StrokeStyle(lineWidth: max(1, s.strokeWidth * k), lineCap: .round, lineJoin: .round)
        switch s.kind {
        case "rectangle", "ellipse", "diamond":
            let path: Path = switch s.kind {
            case "rectangle": Path(roundedRect: rect, cornerRadius: 4 * k)
            case "ellipse": Path(ellipseIn: rect)
            default: Path { p in
                p.move(to: CGPoint(x: rect.midX, y: rect.minY))
                p.addLine(to: CGPoint(x: rect.maxX, y: rect.midY))
                p.addLine(to: CGPoint(x: rect.midX, y: rect.maxY))
                p.addLine(to: CGPoint(x: rect.minX, y: rect.midY))
                p.closeSubpath()
            }
            }
            if let fill = colour(dark ? s.fillDark : s.fill) { c.fill(path, with: .color(fill)) }
            c.stroke(path, with: .color(stroke), style: line)
        case "line", "arrow", "freedraw":
            c.stroke(path(s.points), with: .color(stroke), style: line)
            for head in s.heads { c.stroke(path(head), with: .color(stroke), style: line) }
        case "text":
            // Excalidraw's line height for its own hand.
            let step: CGFloat = 1.25 * s.fontSize * k
            for (i, words) in s.text.components(separatedBy: "\n").enumerated() {
                let text = Text(words).font(.system(size: s.fontSize * k)).foregroundStyle(stroke)
                c.draw(text, at: CGPoint(x: rect.minX, y: rect.minY + CGFloat(i) * step), anchor: .topLeading)
            }
        default:
            break
        }
    }
}

/// The whole drawing as a PNG file, on white with a little room round it, as
/// the web's Save makes it.
@MainActor
private func boardPicture(_ scene: BoardScene) throws -> URL {
    let room = 16.0
    let size = CGSize(width: scene.maxX - scene.minX + 2 * room, height: scene.maxY - scene.minY + 2 * room)
    let place = BoardPlace(offset: CGPoint(x: room - scene.minX, y: room - scene.minY))
    let renderer = ImageRenderer(content: Canvas { ctx, _ in draw(scene.shapes, in: ctx, at: place, dark: false) }
        .frame(width: size.width, height: size.height).background(.white))
    // Twice the size, so words read well; a wide board fits a picture.
    renderer.scale = min(2, 4096 / max(size.width, size.height))
    guard let png = renderer.uiImage?.pngData() else { throw CocoaError(.fileWriteUnknown) }
    let file = FileManager.default.temporaryDirectory.appendingPathComponent("board-\(UUID().uuidString).png")
    try png.write(to: file)
    return file
}

/// A colour of the board ("#rrggbb", the core's; nil for none).
private func colour(_ hex: String) -> Color? {
    RGB(hex: hex).map { Color(red: $0.red, green: $0.green, blue: $0.blue) }
}
