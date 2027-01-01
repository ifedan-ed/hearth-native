// PDFKit and the core's engine agree on a small corpus (the stand-in's
// form with an outline, its long text, its turned pages): the same page
// sizes, the same view space (PageSpace against the core's view_point),
// and the text the engine places where PDFKit finds it. The screens draw
// with PDFKit and place every press, highlight and comment with the
// engine: if the two disagreed, a stroke would land beside the finger.
// Apple platforms only (PDFKit).

#if canImport(PDFKit)
import Foundation
import HearthCore
import PDFKit
import Testing
@testable import HearthKit

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct PdfAgreementTests {
    static let corpus = ["/Documents/Harbour form.pdf", "/Documents/Long read.pdf", "/Documents/Turned.pdf"]
    /// How far apart (points) the two may place a thing.
    static let tolerance = 2.0

    /// PDFKit sees each printed mark as a separate visible annotation
    /// where the person placed it, including on a rotated page.
    @Test func printedBoxMarksAppearOnThePage() async throws {
        let (core, dir) = try makeCore(MemorySecrets())
        _ = try await core.signIn(login: "demo", password: "demo")
        _ = try await core.refreshFolder(path: "/Documents")
        let local = try await core.openFile(path: "/Documents/Turned.pdf").local
        let doc = try PdfDocument.open(path: local, password: nil)
        let shown = dir.appendingPathComponent("marks.pdf")
        defer { try? FileManager.default.removeItem(at: shown) }
        let marks: [PdfFormMark] = [.tick, .cross, .dot]
        for (i, mark) in marks.enumerated() {
            try doc.markBox(page: 0, at: PdfPoint(x: 120 + 30 * Double(i), y: 20), mark: mark, author: "demo")
        }
        try doc.writeShown(path: shown.path)
        let kit = try #require(PDFDocument(url: shown))
        let page = try #require(kit.page(at: 0))
        let space = PageSpace(page)
        let stamps = page.annotations.filter { $0.type == "Stamp" && $0.shouldDisplay }
        #expect(stamps.count == marks.count)
        for i in marks.indices {
            let point = space.page(PdfPoint(x: 120 + 30 * Double(i), y: 20))
            #expect(stamps.contains { $0.bounds.contains(point) })
        }
    }

    @Test func sizesSpacesAndTextAgree() async throws {
        let (core, _) = try makeCore(MemorySecrets())
        _ = try await core.signIn(login: "demo", password: "demo")
        _ = try await core.refreshFolder(path: "/Documents")
        for path in Self.corpus {
            let local = try await core.openFile(path: path).local
            let doc = try PdfDocument.open(path: local, password: nil)
            let kit = try #require(PDFDocument(url: URL(fileURLWithPath: local)))
            let sizes = doc.pageSizes()
            #expect(sizes.count == kit.pageCount, "\(path)")
            for i in 0..<min(sizes.count, 3) {
                let page = try #require(kit.page(at: i))
                let space = PageSpace(page)
                let box = page.bounds(for: .cropBox).applying(page.transform(for: .cropBox))
                #expect(abs(box.width - sizes[i].width) <= 1 && abs(box.height - sizes[i].height) <= 1, "\(path) p\(i + 1) size")
                // A few user-space points through both.
                let crop = page.bounds(for: .cropBox)
                for (fx, fy) in [(0.1, 0.1), (0.5, 0.5), (0.9, 0.2)] {
                    let user = CGPoint(x: crop.minX + crop.width * fx, y: crop.minY + crop.height * fy)
                    let theirs = try doc.viewPoint(page: UInt32(i), user: PdfPoint(x: user.x, y: user.y))
                    let ours = space.view(user)
                    #expect(abs(theirs.x - ours.x) <= Self.tolerance && abs(theirs.y - ours.y) <= Self.tolerance,
                            "\(path) p\(i + 1) \(user): core \(theirs), PDFKit \(ours)")
                }
                // Each of the first lines' words where PDFKit finds them.
                let text = try doc.pageText(page: UInt32(i))
                let lines = Dictionary(grouping: text.glyphs.filter { !$0.text.trimmingCharacters(in: .whitespaces).isEmpty }, by: \.line)
                for line in lines.keys.sorted().prefix(6) {
                    let glyphs = lines[line]!
                    // PDFKit's text in the engine's box for the line's first
                    // glyph (shrunk a little, so a neighbour's edge is left out).
                    let g = glyphs[0].rect
                    let box = space.page(PdfRect(x0: g.x0 + 1, y0: g.y0 + 2, x1: g.x1 - 1, y1: g.y1 - 2))
                    let found = page.selection(for: box)?.string?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                    #expect(found == glyphs[0].text, "\(path) p\(i + 1) line \(line): core \(glyphs[0].text), PDFKit \(found)")
                }
            }
        }
    }
}
#endif
