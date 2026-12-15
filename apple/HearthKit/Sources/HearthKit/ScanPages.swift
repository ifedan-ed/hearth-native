// A scan's arrange grid, as values: the pages in order, each with its
// quarter turns and the part a crop keeps, and what the grid does to them
// (reorder, turn, crop, delete, add more). The PDF itself is made by the
// core (pdf_from_scan), the same on every platform. And a scan's names.

import Foundation
import Observation

/// The part of a page a crop keeps, as fractions of the page as turned
/// (0 to 1 from the left and the top): the whole page by default.
public struct ScanCrop: Equatable, Sendable {
    public var left: Double, top: Double, right: Double, bottom: Double

    public init(left: Double = 0, top: Double = 0, right: Double = 1, bottom: Double = 1) {
        self.left = left
        self.top = top
        self.right = right
        self.bottom = bottom
    }

    /// The smallest part a crop keeps (a tenth of the page).
    public static let min = 0.1

    /// Nothing is cut off.
    public var whole: Bool { left <= 0 && top <= 0 && right >= 1 && bottom >= 1 }

    /// The same part after the page turns a quarter clockwise: what was
    /// the left edge is now the top.
    public var turned: ScanCrop {
        ScanCrop(left: 1 - bottom, top: left, right: 1 - top, bottom: right)
    }

    /// Edges kept inside the page, at least ``min`` apart.
    public var clamped: ScanCrop {
        let l = Swift.min(Swift.max(left, 0), 1 - Self.min)
        let t = Swift.min(Swift.max(top, 0), 1 - Self.min)
        return ScanCrop(left: l, top: t, right: Swift.min(Swift.max(right, l + Self.min), 1),
                        bottom: Swift.min(Swift.max(bottom, t + Self.min), 1))
    }
}

/// One page as arranged: its picture as the scanner made it, the quarter
/// turns clockwise asked for (0 to 3), the part kept. `id` stays with the
/// page through moves.
public struct ScanPage: Identifiable, Equatable, Sendable {
    public let id: Int
    public let file: URL
    public var turns = 0
    public var crop = ScanCrop()

    /// Turned or cropped: its picture is made again when saved.
    public var changed: Bool { turns != 0 || !crop.whole }
}

/// A scan's pages and the arrange grid's actions.
@MainActor
@Observable
public final class ScanPages {
    /// The pages in order.
    public private(set) var pages: [ScanPage] = []
    @ObservationIgnored private var next = 0

    public init(_ files: [URL] = []) { add(files) }

    /// More pages at the end (Add pages).
    public func add(_ files: [URL]) {
        for f in files {
            pages.append(ScanPage(id: next, file: f))
            next += 1
        }
    }

    /// The page at `from` moved to `to` (a drag in the grid).
    public func move(from: Int, to: Int) {
        guard from != to, pages.indices.contains(from), pages.indices.contains(to) else { return }
        pages.insert(pages.remove(at: from), at: to)
    }

    /// Page `id` dropped where page `target` is.
    public func move(_ id: Int, onto target: Int) {
        guard let from = index(of: id), let to = index(of: target) else { return }
        move(from: from, to: to)
    }

    /// Page `id` turned a quarter clockwise, its crop with it.
    public func turn(_ id: Int) {
        update(id) { $0.turns = ($0.turns + 1) % 4; $0.crop = $0.crop.turned }
    }

    /// Page `id` cropped to `crop`.
    public func crop(_ id: Int, to crop: ScanCrop) {
        update(id) { $0.crop = crop.clamped }
    }

    /// Page `id` taken out.
    public func delete(_ id: Int) {
        pages.removeAll { $0.id == id }
    }

    /// Where page `id` is.
    public func index(of id: Int) -> Int? { pages.firstIndex { $0.id == id } }

    private func update(_ id: Int, _ change: (inout ScanPage) -> Void) {
        guard let i = index(of: id) else { return }
        change(&pages[i])
    }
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
