// A drawing as the web draws it: each stroke's filled outline from the
// core's port of perfect-freehand (ink_outline, matched point for point
// with the web), as quadratic curves through the outline's midpoints,
// highlighters first and see-through, near-black ink drawn light on a dark
// page. The same drawing code shows a drawing inside a note and under the
// drawing editor's canvas.

import HearthCore
import HearthKit
import SwiftUI

/// Strokes' outlines as paths in the drawing's units, worked out once per
/// stroke (a stroke never changes in place: its id names its shape).
@MainActor
final class InkPaths {
    private var cache: [String: Path] = [:]

    /// A stroke's outline.
    func path(_ s: InkStroke) -> Path {
        if let p = cache[s.id] { return p }
        let p = Self.outline(inkOutline(stroke: s, live: false))
        if cache.count > 20_000 { cache.removeAll() }
        cache[s.id] = p
        return p
    }

    /// The web's outline(): quadratic curves through the polygon's
    /// midpoints, closed.
    static func outline(_ flat: [Double]) -> Path {
        var path = Path()
        let n = flat.count / 2
        guard n >= 2 else { return path }
        func pt(_ i: Int) -> CGPoint { CGPoint(x: flat[2 * (i % n)], y: flat[2 * (i % n) + 1]) }
        path.move(to: pt(0))
        for i in 0..<n {
            let a = pt(i), b = pt(i + 1)
            path.addQuadCurve(to: CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2), control: a)
        }
        path.closeSubpath()
        return path
    }

    /// Draws strokes into a context scaled from units to points.
    func draw(_ strokes: [InkStroke], scale: CGFloat, in context: inout GraphicsContext, dark: Bool, text: Color) {
        context.scaleBy(x: scale, y: scale)
        // Highlighters under the pens' lines, as the web's file orders them.
        for s in strokes where s.highlighter {
            context.fill(path(s), with: .color(Self.colour(s.color).opacity(0.35)))
        }
        for s in strokes where !s.highlighter {
            let c = dark && inkIsDark(color: s.color) ? text : Self.colour(s.color)
            context.fill(path(s), with: .color(c))
        }
    }

    /// `#rrggbb` as a colour (the web's fallback ink for anything else).
    static func colour(_ hex: String) -> Color {
        guard hex.count == 7, hex.hasPrefix("#"), let v = UInt32(hex.dropFirst(), radix: 16) else {
            return Color(.sRGB, red: 0x1d / 255, green: 0x1d / 255, blue: 0x1f / 255)
        }
        return Color(.sRGB, red: Double(v >> 16 & 0xff) / 255, green: Double(v >> 8 & 0xff) / 255, blue: Double(v & 0xff) / 255)
    }
}

/// A drawing inside a note: shown at its natural size when the column has
/// room, scaled down evenly when not (never cropped or stretched); a tap
/// opens it in the drawing editor.
struct NoteInkBlock: View {
    let src: String
    let session: NoteSession
    /// Bumped when the drawing was saved here: read it again.
    let version: Int
    let loaded: (_ width: CGFloat, _ aspect: CGFloat) -> Void
    let open: () -> Void
    @State private var drawing: InkDrawing?
    @State private var paths = InkPaths()
    @Environment(\.colorScheme) private var scheme
    @Environment(\.colours) private var colours

    var body: some View {
        GeometryReader { geo in
            Canvas { context, size in
                guard let d = drawing, d.width > 0 else { return }
                let scale = min(1, size.width / CGFloat(d.width))
                paths.draw(d.strokes, scale: scale, in: &context, dark: scheme == .dark, text: Color(colours.text))
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
        .background(Color(colours.fill).opacity(drawing?.strokes.isEmpty ?? true ? 1 : 0),
                    in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .contentShape(Rectangle())
        .onTapGesture(perform: open)
        .accessibilityElement()
        .accessibilityLabel("Drawing")
        .accessibilityAddTraits(.isButton)
        .accessibilityIdentifier("note.block.ink")
        .task(id: "\(src)#\(version)") {
            guard let d = try? await session.readInk(src) else { return }
            drawing = d
            if d.width > 0, d.height > 0 { loaded(CGFloat(d.width), CGFloat(d.width / d.height)) }
        }
    }
}
