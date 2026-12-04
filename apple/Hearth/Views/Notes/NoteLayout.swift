// What a note's paragraphs draw besides their text, as Apple Notes draws
// it: a list's bullet or number in the space before the item, a
// checklist's round checkbox (filled in the accent with a tick once
// done), a quote's bar, code's soft box. TextKit 2 makes one layout
// fragment per paragraph; this one reads the paragraph's line (LineBox)
// and draws those around the text.

import HearthCore
import HearthKit
import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// The colours the fragments draw with.
struct NoteInk {
    let text: PlatformColor
    let muted: PlatformColor
    let accent: PlatformColor
    let codeFill: PlatformColor
}

/// A paragraph's layout with its marker, checkbox, bar or box.
final class NoteLineFragment: NSTextLayoutFragment {
    var ink: NoteInk?

    /// The paragraph's line, when it has one (not the title).
    var box: LineBox? {
        guard let p = textElement as? NSTextParagraph, p.attributedString.length > 0 else { return nil }
        return p.attributedString.attribute(.noteLine, at: 0, effectiveRange: nil) as? LineBox
    }

    /// The paragraph's head indent (lists, quotes, code step in by it).
    private var headIndent: CGFloat {
        guard let p = textElement as? NSTextParagraph, p.attributedString.length > 0,
              let style = p.attributedString.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
        else { return 0 }
        return style.headIndent
    }

    /// Where the paragraph's left edge is, in the fragment's own space:
    /// TextKit may start the fragment where the text starts (after the
    /// indent), so the edge is found from the first line's text, less the
    /// indent. Markers, circles, bars and boxes are drawn from it.
    private var leftEdge: CGFloat {
        (textLineFragments.first?.typographicBounds.minX ?? 0) - headIndent
    }

    /// The text container's width (code's box spans it).
    private var columnWidth: CGFloat {
        let c = textLayoutManager?.textContainer
        return (c?.size.width ?? layoutFragmentFrame.width) - 2 * (c?.lineFragmentPadding ?? 0)
    }

    /// Code's box, quotes' bars, the circle and markers reach past the
    /// text's own bounds, into the indent.
    override var renderingSurfaceBounds: CGRect {
        let b = super.renderingSurfaceBounds
        guard box != nil else { return b }
        return b.union(CGRect(x: leftEdge, y: -4, width: columnWidth, height: layoutFragmentFrame.height + 8))
    }

    override func draw(at point: CGPoint, in context: CGContext) {
        guard let ink, let box else {
            super.draw(at: point, in: context)
            return
        }
        let line = box.line
        let frame = layoutFragmentFrame
        // The paragraph's left edge where this fragment is drawn.
        let edge = point.x + leftEdge
        let quoteIndent = CGFloat(line.quote) * NoteMetrics.quoteStep
        if line.kind == .code || line.kind == .markdown {
            let rect = CGRect(x: edge + quoteIndent, y: point.y - 2, width: columnWidth - quoteIndent,
                              height: frame.height - paragraphSpacingAfter + 4)
            context.addPath(CGPath(roundedRect: rect, cornerWidth: 8, cornerHeight: 8, transform: nil))
            context.setFillColor(ink.codeFill.cgColor)
            context.fillPath()
        }
        for level in 0..<Int(line.quote) {
            let x = edge + CGFloat(level) * NoteMetrics.quoteStep + 2
            let rect = CGRect(x: x, y: point.y, width: NoteMetrics.quoteBar, height: frame.height - paragraphSpacingAfter)
            context.addPath(CGPath(roundedRect: rect, cornerWidth: 1.5, cornerHeight: 1.5, transform: nil))
            context.setFillColor(ink.muted.withAlphaComponent(0.5).cgColor)
            context.fillPath()
        }
        super.draw(at: point, in: context)
        guard let first = textLineFragments.first, !line.cont else { return }
        let bounds = first.typographicBounds
        // The circle is centred on the first line of text.
        let midY = point.y + bounds.midY
        switch line.kind {
        case .task:
            let x = edge + quoteIndent + CGFloat(max(1, line.depth) - 1) * NoteMetrics.listStep
            drawCheckbox(context, CGRect(x: x, y: midY - NoteMetrics.checkbox / 2, width: NoteMetrics.checkbox,
                                         height: NoteMetrics.checkbox), checked: line.checked, ink: ink)
        case .bullet, .numbered:
            guard let marker = box.marker else { return }
            let textStart = point.x + bounds.minX
            let font = firstFont ?? NoteText.font(line)
            let text = NSAttributedString(string: marker, attributes: [.font: font, .foregroundColor: line.kind == .bullet ? ink.accent : ink.text])
            let size = text.size()
            let baseline = point.y + bounds.minY + first.glyphOrigin.y
            let origin = CGPoint(x: textStart - size.width - 8, y: baseline - font.ascender)
            drawText(text, at: origin, in: context)
        default:
            break
        }
    }

    /// The space after the paragraph (not part of its box or bar).
    private var paragraphSpacingAfter: CGFloat {
        guard let p = textElement as? NSTextParagraph, p.attributedString.length > 0,
              let style = p.attributedString.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
        else { return 0 }
        return style.paragraphSpacing
    }

    /// The font the paragraph's first character is set in (the marker
    /// matches its size).
    private var firstFont: PlatformFont? {
        guard let p = textElement as? NSTextParagraph, p.attributedString.length > 0 else { return nil }
        return p.attributedString.attribute(.font, at: 0, effectiveRange: nil) as? PlatformFont
    }

    /// Apple Notes' checkbox: a thin grey ring, or the accent's disc with a
    /// white tick.
    private func drawCheckbox(_ c: CGContext, _ rect: CGRect, checked: Bool, ink: NoteInk) {
        let ring = rect.insetBy(dx: 1, dy: 1)
        if checked {
            c.setFillColor(ink.accent.cgColor)
            c.fillEllipse(in: ring)
            c.setStrokeColor(PlatformColor.white.cgColor)
            c.setLineWidth(2)
            c.setLineCap(.round)
            c.setLineJoin(.round)
            // Both text views draw with y growing downwards.
            c.move(to: CGPoint(x: ring.minX + ring.width * 0.28, y: ring.midY + ring.height * 0.02))
            c.addLine(to: CGPoint(x: ring.minX + ring.width * 0.44, y: ring.midY + ring.height * 0.18))
            c.addLine(to: CGPoint(x: ring.minX + ring.width * 0.73, y: ring.midY - ring.height * 0.16))
            c.strokePath()
        } else {
            c.setStrokeColor(ink.muted.withAlphaComponent(0.6).cgColor)
            c.setLineWidth(1.5)
            c.strokeEllipse(in: ring)
        }
    }

    private func drawText(_ text: NSAttributedString, at origin: CGPoint, in context: CGContext) {
        #if os(iOS)
        UIGraphicsPushContext(context)
        text.draw(at: origin)
        UIGraphicsPopContext()
        #else
        let previous = NSGraphicsContext.current
        NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: true)
        text.draw(at: origin)
        NSGraphicsContext.current = previous
        #endif
    }

    /// Whether a point (in the fragment's frame) is on its checkbox.
    func checkboxContains(_ p: CGPoint) -> Bool {
        guard let line = box?.line, line.kind == .task, !line.cont, let first = textLineFragments.first else { return false }
        let quoteIndent = CGFloat(line.quote) * NoteMetrics.quoteStep
        let x = leftEdge + quoteIndent + CGFloat(max(1, line.depth) - 1) * NoteMetrics.listStep
        let local = CGPoint(x: p.x - layoutFragmentFrame.minX, y: p.y - layoutFragmentFrame.minY)
        let hit = CGRect(x: x - 8, y: first.typographicBounds.midY - NoteMetrics.checkbox / 2 - 8,
                         width: NoteMetrics.checkbox + 16, height: NoteMetrics.checkbox + 16)
        return hit.contains(local)
    }
}
