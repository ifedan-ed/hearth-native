// A scan's pages as one PDF, and a scan's names. The pages come from the
// document camera as JPEG pictures; the PDF carries each one as is
// (DCTDecode), one page per picture, the page's shape the picture's, so
// nothing is recompressed and the file stays small. Foundation only, so
// it is tested on Linux with the rest of HearthKit.

import Foundation

public enum ScanPDF {
    /// Why pages could not be made into a PDF.
    public enum Failure: Error, Equatable {
        case noPages
        /// Page `index` is not a JPEG whose size can be read.
        case notJPEG(index: Int)
    }

    /// The width of a page in points (A4's); the height follows the picture.
    static let pageWidth = 595.0

    /// One PDF of `pages` (JPEG data), a page each, in order.
    public static func make(pages: [Data]) throws -> Data {
        guard !pages.isEmpty else { throw Failure.noPages }
        let sizes = try pages.enumerated().map { i, d in
            guard let s = jpegSize(d) else { throw Failure.notJPEG(index: i) }
            return s
        }
        var out = Data("%PDF-1.4\n%\u{E2}\u{E3}\u{CF}\u{D3}\n".utf8)
        var offsets: [Int] = []
        func object(_ n: Int, _ body: Data) {
            offsets.append(out.count)
            out.append(Data("\(n) 0 obj\n".utf8))
            out.append(body)
            out.append(Data("\nendobj\n".utf8))
        }
        // Objects: 1 catalog, 2 pages, then per page: page, content, image.
        let n = pages.count
        let pageIDs = (0..<n).map { 3 + $0 * 3 }
        object(1, Data("<< /Type /Catalog /Pages 2 0 R >>".utf8))
        object(2, Data("<< /Type /Pages /Kids [\(pageIDs.map { "\($0) 0 R" }.joined(separator: " "))] /Count \(n) >>".utf8))
        for (i, data) in pages.enumerated() {
            let (w, h) = sizes[i]
            let pw = pageWidth, ph = (pageWidth * Double(h) / Double(w)).rounded()
            let page = pageIDs[i], content = page + 1, image = page + 2
            object(page, Data("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 \(fmt(pw)) \(fmt(ph))] /Resources << /XObject << /Im0 \(image) 0 R >> >> /Contents \(content) 0 R >>".utf8))
            let draw = Data("q \(fmt(pw)) 0 0 \(fmt(ph)) 0 0 cm /Im0 Do Q".utf8)
            var stream = Data("<< /Length \(draw.count) >>\nstream\n".utf8)
            stream.append(draw)
            stream.append(Data("\nendstream".utf8))
            object(content, stream)
            var img = Data("<< /Type /XObject /Subtype /Image /Width \(w) /Height \(h) /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length \(data.count) >>\nstream\n".utf8)
            img.append(data)
            img.append(Data("\nendstream".utf8))
            object(image, img)
        }
        let xref = out.count
        var table = "xref\n0 \(offsets.count + 1)\n0000000000 65535 f \n"
        for o in offsets { table += String(format: "%010d 00000 n \n", o) }
        table += "trailer\n<< /Size \(offsets.count + 1) /Root 1 0 R >>\nstartxref\n\(xref)\n%%EOF\n"
        out.append(Data(table.utf8))
        return out
    }

    /// A JPEG's width and height, from its start-of-frame marker.
    static func jpegSize(_ d: Data) -> (Int, Int)? {
        let b = [UInt8](d)
        guard b.count > 4, b[0] == 0xFF, b[1] == 0xD8 else { return nil }
        var i = 2
        while i + 9 < b.count {
            guard b[i] == 0xFF else { return nil }
            let marker = b[i + 1]
            let length = Int(b[i + 2]) << 8 | Int(b[i + 3])
            // SOF0 to SOF15, not DHT (C4), JPG (C8) or DAC (CC).
            if (0xC0...0xCF).contains(marker) && ![0xC4, 0xC8, 0xCC].contains(marker) {
                let h = Int(b[i + 5]) << 8 | Int(b[i + 6])
                let w = Int(b[i + 7]) << 8 | Int(b[i + 8])
                return w > 0 && h > 0 ? (w, h) : nil
            }
            i += 2 + length
        }
        return nil
    }

    private static func fmt(_ v: Double) -> String { String(Int(v.rounded())) }
}

/// A scan's names: "Scan 2026-11-29 14.05", with one extension.
public enum ScanNames {
    public static func defaultName(_ now: Date = Date(), calendar: Calendar = .current) -> String {
        let c = calendar.dateComponents([.year, .month, .day, .hour, .minute], from: now)
        return String(format: "Scan %04d-%02d-%02d %02d.%02d", c.year!, c.month!, c.day!, c.hour!, c.minute!)
    }

    /// The file's name for `name`: `.pdf`, or `.jpg` (with ` - n` for page
    /// `page` of several).
    public static func fileName(_ name: String, pdf: Bool, page: Int? = nil) -> String {
        var stem = name.trimmingCharacters(in: .whitespaces)
        for ext in [".pdf", ".jpg"] where stem.lowercased().hasSuffix(ext) { stem = String(stem.dropLast(ext.count)) }
        if stem.isEmpty { stem = defaultName() }
        if pdf { return stem + ".pdf" }
        return page.map { "\(stem) - \($0).jpg" } ?? stem + ".jpg"
    }
}
