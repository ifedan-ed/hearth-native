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
                    let mid = PdfPoint(x: (glyphs[0].rect.x0 + glyphs[0].rect.x1) / 2, y: (glyphs[0].rect.y0 + glyphs[0].rect.y1) / 2)
                    let at = space.page(mid)
                    let kitIndex = page.characterIndex(at: at)
                    #expect(kitIndex >= 0, "\(path) p\(i + 1) line \(line): PDFKit finds no character at \(mid)")
                    // PDFKit counts in UTF-16 units of its string (a line's
                    // "\r\n" is two), so it is read as an NSString.
                    if kitIndex >= 0, let s = page.string as NSString?, kitIndex < s.length {
                        let ch = s.substring(with: NSRange(location: kitIndex, length: 1))
                        #expect(ch == glyphs[0].text, "\(path) p\(i + 1) line \(line): core \(glyphs[0].text), PDFKit \(ch)")
                    }
                }
            }
        }
    }
}
#endif
