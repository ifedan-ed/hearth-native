// A scan's arrange grid and its names (the PDF is the core's, tested
// there: core/crates/pdf/src/scan.rs).

import Foundation
import Testing
@testable import HearthKit

@MainActor
struct ScanTests {
    private func names(_ p: ScanPages) -> [String] { p.pages.map(\.file.lastPathComponent) }
    private func files(_ n: String...) -> [URL] { n.map { URL(fileURLWithPath: "/scan/\($0)") } }

    @Test func pagesMoveTurnAndGo() {
        let p = ScanPages(files("a.jpg", "b.jpg", "c.jpg"))
        p.move(from: 2, to: 0)
        #expect(names(p) == ["c.jpg", "a.jpg", "b.jpg"])
        p.move(from: 0, to: 9)
        #expect(names(p) == ["c.jpg", "a.jpg", "b.jpg"])
        p.move(p.pages[2].id, onto: p.pages[0].id)
        #expect(names(p) == ["b.jpg", "c.jpg", "a.jpg"])

        let a = p.pages[2].id
        p.turn(a)
        #expect(p.pages[2].turns == 1 && p.pages[2].changed)
        for _ in 0..<3 { p.turn(a) }
        #expect(p.pages[2].turns == 0 && !p.pages[2].changed)

        p.delete(p.pages[0].id)
        p.add(files("d.jpg"))
        #expect(names(p) == ["c.jpg", "a.jpg", "d.jpg"])
        #expect(Set(p.pages.map(\.id)).count == 3)
    }

    @Test func aCropTurnsWithItsPage() {
        let p = ScanPages(files("a.jpg"))
        let id = p.pages[0].id
        p.crop(id, to: ScanCrop(left: 0, top: 0, right: 0.5, bottom: 1))
        p.turn(id)
        #expect(p.pages[0].crop == ScanCrop(left: 0, top: 0, right: 1, bottom: 0.5))
        for _ in 0..<3 { p.turn(id) }
        #expect(p.pages[0].crop == ScanCrop(left: 0, top: 0, right: 0.5, bottom: 1))
    }

    @Test func aCropStaysInsideThePage() {
        let c = ScanCrop(left: -0.2, top: 0.95, right: 1.4, bottom: 0.9).clamped
        #expect(c.left == 0 && c.right == 1)
        #expect(abs(c.top - 0.9) < 1e-9 && abs(c.bottom - 1) < 1e-9)
        #expect(ScanCrop().whole)
        #expect(!ScanCrop(left: 0.1).whole)
    }

    @Test func namesCarryTheDateAndOneExtension() {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "UTC")!
        let now = cal.date(from: DateComponents(year: 2026, month: 11, day: 29, hour: 14, minute: 5))!
        #expect(ScanNames.defaultName(now, calendar: cal) == "Scan 2026-11-29 14.05")
        #expect(ScanNames.fileName("Bill.pdf", pdf: true) == "Bill.pdf")
        #expect(ScanNames.fileName("Bill", pdf: false, page: 2) == "Bill - 2.jpg")
    }
}
