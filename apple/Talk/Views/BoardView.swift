// The call's whiteboard (Hearth's call/Board.tsx; the core's board.rs):
// the drawing everyone in this room of the call shares, shown as the web
// draws it with Excalidraw, scaled to fit a white card. The app shows the
// board; drawing on it is the web's.

import HearthCore
import HearthKit
import SwiftUI

struct BoardView: View {
    let scene: BoardScene

    var body: some View {
        Canvas { ctx, size in
            let w = max(scene.maxX - scene.minX, 1), h = max(scene.maxY - scene.minY, 1)
            let pad = 16.0
            let k = min((size.width - pad * 2) / w, (size.height - pad * 2) / h, 2)
            let ox = (size.width - w * k) / 2 - scene.minX * k, oy = (size.height - h * k) / 2 - scene.minY * k
            let at = { (x: Double, y: Double) in CGPoint(x: ox + x * k, y: oy + y * k) }
            for s in scene.shapes {
                let rect = CGRect(origin: at(s.x, s.y), size: CGSize(width: s.width * k, height: s.height * k))
                var c = ctx
                if s.angle != 0 {
                    c.translateBy(x: rect.midX, y: rect.midY)
                    c.rotate(by: .radians(s.angle))
                    c.translateBy(x: -rect.midX, y: -rect.midY)
                }
                let stroke = colour(s.stroke) ?? .black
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
                    if let fill = colour(s.fill) { c.fill(path, with: .color(fill)) }
                    c.stroke(path, with: .color(stroke), style: line)
                case "line", "arrow", "freedraw":
                    var path = Path()
                    for (i, p) in s.points.enumerated() {
                        if i == 0 { path.move(to: at(p.x, p.y)) } else { path.addLine(to: at(p.x, p.y)) }
                    }
                    c.stroke(path, with: .color(stroke), style: line)
                case "text":
                    let text = Text(s.text).font(.system(size: max(6, s.fontSize * k))).foregroundStyle(stroke)
                    c.draw(text, at: rect.origin, anchor: .topLeading)
                default:
                    break
                }
            }
        }
        .background(.white, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .accessibilityElement()
        .accessibilityLabel("Whiteboard")
        .accessibilityValue(scene.shapes.count == 1 ? "1 shape" : "\(scene.shapes.count) shapes")
        .accessibilityIdentifier("call.board")
    }
}

/// A colour of the board ("#rrggbb", the core's; nil for none).
private func colour(_ hex: String) -> Color? {
    RGB(hex: hex).map { Color(red: $0.red, green: $0.green, blue: $0.blue) }
}
