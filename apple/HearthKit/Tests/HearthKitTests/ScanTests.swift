// A scan's pages made into a PDF, and its names.

import Foundation
import Testing
@testable import HearthKit

/// A JPEG's head with a start-of-frame of `w` by `h` (the PDF needs only
/// the size; the picture's bytes are carried as they are).
func jpeg(_ w: Int, _ h: Int) -> Data {
    var b: [UInt8] = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10] + Array(repeating: 0, count: 14)
    b += [0xFF, 0xC0, 0x00, 0x11, 0x08, UInt8(h >> 8), UInt8(h & 0xFF), UInt8(w >> 8), UInt8(w & 0xFF), 0x03]
    b += Array(repeating: 0, count: 9) + [0xFF, 0xD9]
    return Data(b)
}

struct ScanTests {
    @Test func pagesBecomeOnePDFAPageEach() throws {
        let pdf = try ScanPDF.make(pages: [jpeg(1240, 1754), jpeg(1754, 1240)])
        let text = String(decoding: pdf, as: UTF8.self)
        #expect(text.hasPrefix("%PDF-1.4"))
        #expect(text.contains("/Count 2"))
        #expect(text.components(separatedBy: "/Subtype /Image").count == 3)
        // A4 wide; the height follows each picture.
        #expect(text.contains("/MediaBox [0 0 595 842]"))
        #expect(text.contains("/MediaBox [0 0 595 421]"))
        #expect(text.hasSuffix("%%EOF\n"))
        // The xref points at each object.
        let start = try #require(text.range(of: "startxref\n"))
        let xref = Int(text[start.upperBound...].prefix { $0.isNumber })!
        #expect(String(decoding: pdf[xref..<(xref + 4)], as: UTF8.self) == "xref")
    }

    @Test func notAPictureIsRefused() {
        #expect(throws: ScanPDF.Failure.notJPEG(index: 1)) { try ScanPDF.make(pages: [jpeg(10, 10), Data("x".utf8)]) }
        #expect(throws: ScanPDF.Failure.noPages) { try ScanPDF.make(pages: []) }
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
