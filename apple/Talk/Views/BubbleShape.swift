// A bubble's outline (docs/design.md, Hearth Talk, "Bubbles"): a rounded
// rectangle, and for the last bubble of a run a small tail at the foot of
// its sender's side: the side's edge curves out to a point level with the
// bubble's foot. The tail is drawn outside the rectangle, in the gutter
// every bubble keeps at its sender's side, so bubbles with and without it
// stand in one line.

import SwiftUI

struct BubbleShape: Shape {
    enum Tail: Equatable {
        case none
        /// At the left foot (others' bubbles, left to right).
        case left
        /// At the right foot (one's own, left to right).
        case right
    }

    let tail: Tail

    /// The corners' radius.
    static let radius: CGFloat = 18
    /// How far the tail reaches past the bubble's side (the gutter).
    static let tailWidth: CGFloat = 6
    /// How far up the side the tail starts.
    private static let tailHeight: CGFloat = 12

    func path(in rect: CGRect) -> Path {
        let r = min(Self.radius, rect.height / 2, rect.width / 2)
        guard tail != .none else {
            return Path(roundedRect: rect, cornerRadius: r)
        }
        // Drawn with the tail at the right, clockwise from the top's
        // left end, as one outline (two overlapping outlines could cancel
        // where they cross); mirrored for the left.
        var p = Path()
        let (x0, x1, y0, y1) = (rect.minX, rect.maxX, rect.minY, rect.maxY)
        p.move(to: CGPoint(x: x0 + r, y: y0))
        p.addLine(to: CGPoint(x: x1 - r, y: y0))
        p.addArc(tangent1End: CGPoint(x: x1, y: y0), tangent2End: CGPoint(x: x1, y: y0 + r), radius: r)
        p.addLine(to: CGPoint(x: x1, y: max(y0 + r, y1 - Self.tailHeight)))
        p.addQuadCurve(to: CGPoint(x: x1 + Self.tailWidth, y: y1), control: CGPoint(x: x1, y: y1 - 1))
        p.addLine(to: CGPoint(x: x0 + r, y: y1))
        p.addArc(tangent1End: CGPoint(x: x0, y: y1), tangent2End: CGPoint(x: x0, y: y1 - r), radius: r)
        p.addLine(to: CGPoint(x: x0, y: y0 + r))
        p.addArc(tangent1End: CGPoint(x: x0, y: y0), tangent2End: CGPoint(x: x0 + r, y: y0), radius: r)
        p.closeSubpath()
        guard tail == .left else { return p }
        return p.applying(CGAffineTransform(a: -1, b: 0, c: 0, d: 1, tx: rect.minX + rect.maxX, ty: 0))
    }
}
