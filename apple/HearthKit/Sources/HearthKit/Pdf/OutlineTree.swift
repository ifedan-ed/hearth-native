// A PDF's contents (its outline) as a tree one can fold and filter, below
// the view (Hearth's PdfOutlineSheet): the web's ui/outline/model.ts for
// the Apple apps. The core hands the outline as entries in reading order
// with their depth; this works out each entry's parent and the end of its
// subtree once, so what is shown, what a filter keeps and the entry one
// is reading are each one pass over arrays, however long the book.

import Foundation
import HearthCore

public struct OutlineTree: Sendable {
    /// Each entry's title, depth (0 at the top), page (from 0; nil when
    /// it goes elsewhere), parent (nil at the top) and the index after its
    /// last descendant (its subtree is i+1 ..< end[i]).
    public let titles: [String]
    public let depth: [Int]
    public let pages: [Int?]
    public let parent: [Int?]
    public let end: [Int]

    /// An outline from the core's entries.
    public init(_ entries: [PdfOutlineEntry]) {
        self.init(titles: entries.map(\.title), depths: entries.map { Int($0.depth) }, pages: entries.map { $0.page.map(Int.init) })
    }

    /// An outline from its parts in reading order. A depth more than one
    /// below the entry before is taken as one below it (a file's outline
    /// cannot skip a level; the core's never does).
    public init(titles: [String], depths: [Int], pages: [Int?]) {
        let n = titles.count
        var depth = [Int](repeating: 0, count: n)
        var parent = [Int?](repeating: nil, count: n)
        var end = [Int](repeating: 0, count: n)
        // The open ancestors, deepest last.
        var path: [Int] = []
        for i in 0..<n {
            let d = min(max(0, depths[i]), path.count)
            while path.count > d { end[path.removeLast()] = i }
            depth[i] = d
            parent[i] = path.last
            path.append(i)
        }
        for p in path { end[p] = n }
        self.titles = titles.map { $0.isEmpty ? "Untitled" : $0 }
        self.depth = depth
        self.pages = pages
        self.parent = parent
        self.end = end
    }

    public var count: Int { titles.count }

    /// Whether entry i has entries under it.
    public func hasKids(_ i: Int) -> Bool { end[i] > i + 1 }

    /// Whether any entry has entries under it (else there is nothing to
    /// expand or collapse).
    public var nested: Bool { (0..<count).contains(where: hasKids) }

    /// The entries shown when those in open are expanded.
    public func visible(_ open: Set<Int>) -> [Int] {
        var out: [Int] = []
        var i = 0
        while i < count {
            out.append(i)
            i = hasKids(i) && !open.contains(i) ? end[i] : i + 1
        }
        return out
    }

    /// What the sheet opens with: the top level expanded, the rest folded.
    public var firstOpen: Set<Int> { Set((0..<count).filter { depth[$0] == 0 && hasKids($0) }) }

    /// Every entry with entries under it expanded.
    public var allOpen: Set<Int> { Set((0..<count).filter(hasKids)) }

    /// open with entry i's ancestors expanded too, so i is shown.
    public func withPath(_ open: Set<Int>, to i: Int) -> Set<Int> {
        var s = open
        var p = parent[i]
        while let q = p {
            s.insert(q)
            p = parent[q]
        }
        return s
    }

    /// What a filter found: the entries to show (the matches and the path
    /// to each, in reading order) and, per match, the ranges of its title
    /// that match (case and accents ignored).
    public struct Hits: Sendable {
        public let rows: [Int]
        public let marks: [Int: [Range<String.Index>]]
        public var count: Int { marks.count }
    }

    /// The entries whose title holds the query, with their paths.
    public func filter(_ query: String) -> Hits {
        let q = query.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        guard !q.isEmpty else { return Hits(rows: [], marks: [:]) }
        var marks: [Int: [Range<String.Index>]] = [:]
        var keep = [Bool](repeating: false, count: count)
        for i in 0..<count {
            let t = titles[i]
            var ranges: [Range<String.Index>] = []
            var from = t.startIndex
            while from < t.endIndex, let r = t.range(of: q, options: [.caseInsensitive, .diacriticInsensitive], range: from..<t.endIndex) {
                ranges.append(r)
                from = r.upperBound
            }
            if !ranges.isEmpty {
                marks[i] = ranges
                keep[i] = true
            }
        }
        // Each kept entry keeps its parent (parents come first, so from the end).
        for i in stride(from: count - 1, through: 0, by: -1) where keep[i] {
            if let p = parent[i] { keep[p] = true }
        }
        return Hits(rows: (0..<count).filter { keep[$0] }, marks: marks)
    }

    /// The entry one is reading on page (from 0): of the entries whose
    /// page is known and not past it, the one furthest on; of several on
    /// the same page, the last (the most particular). nil when none is.
    public func current(page: Int) -> Int? {
        var best: Int?
        var bestPage = Int.min
        for i in 0..<count {
            guard let p = pages[i], p <= page, p >= bestPage else { continue }
            best = i
            bestPage = p
        }
        return best
    }
}
