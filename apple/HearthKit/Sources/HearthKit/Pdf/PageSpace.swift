// One page's view space against PDFKit's page space: the core's view
// space is points from the page's top left, y down, after /Rotate; PDFKit's
// page space is the PDF's user space. The page's own transform for its
// crop box turns one into the other. Apple platforms only (PDFKit);
// PdfAgreementTests checks it against the core's conversions.

#if canImport(PDFKit)
import CoreGraphics
import HearthCore
import PDFKit

/// One page's view space against PDFKit's page space.
public struct PageSpace {
    /// PDFKit's page space into the rotated crop box (origin bottom left).
    private let toBox: CGAffineTransform
    /// The rotated crop box's left and top (view space starts there, its
    /// y running down).
    private let left: CGFloat
    private let top: CGFloat

    public init(_ page: PDFPage) {
        toBox = page.transform(for: .cropBox)
        let box = page.bounds(for: .cropBox).applying(toBox)
        left = box.minX
        top = box.maxY
    }

    public func view(_ p: CGPoint) -> PdfPoint {
        let b = p.applying(toBox)
        return PdfPoint(x: b.x - left, y: top - b.y)
    }

    public func page(_ v: PdfPoint) -> CGPoint {
        CGPoint(x: v.x + left, y: top - v.y).applying(toBox.inverted())
    }

    public func page(_ r: PdfRect) -> CGRect {
        let a = page(PdfPoint(x: r.x0, y: r.y0)), b = page(PdfPoint(x: r.x1, y: r.y1))
        return CGRect(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y))
    }
}
#endif
