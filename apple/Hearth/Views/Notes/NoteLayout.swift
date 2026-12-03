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

    /// Code's box and quotes' bars reach past the text's own bounds.
    override var renderingSurfaceBounds: CGRect {
        let b = super.renderingSurfaceBounds
        guard let line = box?.line, line.kind == .code || line.kind == .markdown || line.quote > 0 || line.kind == .task else { return b }
        let frame = layoutFragmentFrame
        return b.union(CGRect(x: 0, y: -4, width: frame.width, height: frame.height + 8))
    }

    override func draw(at point: CGPoint, in context: CGContext) {
        guard let ink, let box else {
            super.draw(at: point, in: context)
            return
        }
        let line = box.line
        let frame = layoutFragmentFrame
        let quoteIndent = CGFloat(line.quote) * NoteMetrics.quoteStep
        if line.kind == .code || line.kind == .markdown {
            let rect = CGRect(x: point.x + quoteIndent, y: point.y - 2, width: frame.width - quoteIndent,
                              height: frame.height - paragraphSpacingAfter + 4)
            context.addPath(CGPath(roundedRect: rect, cornerWidth: 8, cornerHeight: 8, transform: nil))
            context.setFillColor(ink.codeFill.cgColor)
            context.fillPath()
        }
        for level in 0..<Int(line.quote) {
            let x = point.x + CGFloat(level) * NoteMetrics.quoteStep + 2
            let rect = CGRect(x: x, y: point.y, width: NoteMetrics.quoteBar, height: frame.height - paragraphSpacingAfter)
            context.addPath(CGPath(roundedRect: rect, cornerWidth: 1.5, cornerHeight: 1.5, transform: nil))
            context.setFillColor(ink.muted.withAlphaComponent(0.5).cgColor)
            context.fillPath()
        }
        super.draw(at: point, in: context)
        guard let first = textLineFragments.first, !line.cont else { return }
        let bounds = first.typographicBounds
        let midY = point.y + bounds.midY
        switch line.kind {
        case .task:
            let x = point.x + quoteIndent + CGFloat(max(1, line.depth) - 1) * NoteMetrics.listStep
            drawCheckbox(context, CGRect(x: x, y: midY - NoteMetrics.checkbox / 2, width: NoteMetrics.checkbox,
                                         height: NoteMetrics.checkbox), checked: line.checked, ink: ink)
        case .bullet, .numbered:
            guard let marker = box.marker else { return }
            let indent = quoteIndent + CGFloat(line.depth) * NoteMetrics.listStep
            let font = firstFont ?? NoteText.font(line)
            let text = NSAttributedString(string: marker, attributes: [.font: font, .foregroundColor: line.kind == .bullet ? ink.accent : ink.text])
            let size = text.size()
            let baseline = point.y + bounds.minY + first.glyphOrigin.y
            let origin = CGPoint(x: point.x + indent - size.width - 8, y: baseline - font.ascender)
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
        let x = quoteIndent + CGFloat(max(1, line.depth) - 1) * NoteMetrics.listStep
        let local = CGPoint(x: p.x - layoutFragmentFrame.minX, y: p.y - layoutFragmentFrame.minY)
        let hit = CGRect(x: x - 8, y: first.typographicBounds.midY - NoteMetrics.checkbox / 2 - 8,
                         width: NoteMetrics.checkbox + 16, height: NoteMetrics.checkbox + 16)
        return hit.contains(local)
    }
}
