// The PDF contents' tree (OutlineTree): parents and subtrees from depths,
// what shows with the top level expanded, the filter (case and accents
// ignored, with the path to each match), the entry one is reading, and a
// book of thousands of entries quickly.

import Foundation
import Testing
@testable import HearthKit

struct OutlineTreeTests {
    // Preface; Anatomy > The heart > (Valves, Chambers), The lungs; Index.
    let small = OutlineTree(
        titles: ["Preface", "Anatomy", "The heart", "Valves", "Chambers", "The lungs", "Index"],
        depths: [0, 0, 1, 2, 2, 1, 0],
        pages: [0, 2, 2, 3, 5, 8, nil])

    @Test func parentsAndSubtrees() {
        #expect(small.parent == [nil, nil, 1, 2, 2, 1, nil])
        #expect(small.end == [1, 6, 5, 4, 5, 6, 7])
        #expect(small.hasKids(1) && !small.hasKids(3))
        #expect(small.nested)
    }

    @Test func opensWithTheTopLevelExpanded() {
        #expect(small.visible(small.firstOpen).map { small.titles[$0] } == ["Preface", "Anatomy", "The heart", "The lungs", "Index"])
        #expect(small.visible([]).count == 3)
        #expect(small.visible(small.allOpen).count == 7)
        #expect(small.withPath([], to: 3) == [1, 2])
    }

    @Test func aSkippedLevelHangsUnderTheEntryBefore() {
        let t = OutlineTree(titles: ["A", "B", "C"], depths: [0, 3, 1], pages: [0, 1, 2])
        #expect(t.depth == [0, 1, 1])
        #expect(t.parent == [nil, 0, 0])
    }

    @Test func filtersIgnoringCaseAndAccents() {
        let t = OutlineTree(titles: ["Éléments de Géométrie", "Algebra", "GEOMETRIE appliquée", "Théorème"], depths: [0, 0, 0, 1], pages: [0, 1, 2, 3])
        let h = t.filter("géomé")
        #expect(h.rows == [0, 2])
        #expect(h.count == 2)
        #expect(h.marks[0].map { $0.map { String(t.titles[0][$0]) } } == ["Géomé"])
        #expect(h.marks[2].map { $0.map { String(t.titles[2][$0]) } } == ["GEOME"])
        // The path to a match is shown; the match marked.
        let deep = t.filter("THEOREME")
        #expect(deep.rows == [2, 3])
        #expect(deep.count == 1)
        #expect(t.filter("zzz").rows.isEmpty)
        #expect(t.filter("   ").rows.isEmpty)
        // Every place in a title is marked.
        #expect(small.filter("e").marks[2]?.count == 2)
    }

    @Test func theEntryBeingRead() {
        #expect(small.current(page: 0) == 0)
        #expect(small.current(page: 1) == 0)
        // Two entries on page 2: the later, more particular one.
        #expect(small.current(page: 2) == 2)
        #expect(small.current(page: 4) == 3)
        #expect(small.current(page: 100) == 5)
        #expect(OutlineTree(titles: ["A"], depths: [0], pages: [5]).current(page: 2) == nil)
    }

    @Test func thousandsOfEntriesQuickly() {
        // 10 parts x 20 chapters x 50 sections: 10,210 entries.
        var titles: [String] = [], depths: [Int] = [], pages: [Int?] = []
        for p in 1...10 {
            titles.append("Part \(p)"); depths.append(0); pages.append(titles.count - 1)
            for c in 1...20 {
                titles.append("Chapter \(p).\(c)"); depths.append(1); pages.append(titles.count - 1)
                for s in 1...50 { titles.append("Section \(p).\(c).\(s)"); depths.append(2); pages.append(titles.count - 1) }
            }
        }
        let start = Date()
        let t = OutlineTree(titles: titles, depths: depths, pages: pages)
        #expect(t.count == 10_210)
        #expect(t.visible(t.firstOpen).count == 210)
        #expect(t.filter("section 7.13.4").count == 11)
        #expect(t.current(page: 5000) == 5000)
        // Generous for a loaded test machine: a keystroke's filter stays quick.
        #expect(Date().timeIntervalSince(start) < 2)
    }
}
