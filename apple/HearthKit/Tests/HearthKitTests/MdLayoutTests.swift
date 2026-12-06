// The layout of an answer as selectable text (MdLayout), over the core's
// own Markdown parser and the stand-in's long answer
// (core/crates/copilot/tests/fixtures/long-answer.md): which blocks share
// one text, and the exact characters a selection copies from it. The
// iPhone UI test (testCopilotSelect) expects the same characters on the
// pasteboard after Select All and Copy.

import Foundation
import HearthCore
import Testing
@testable import HearthKit

struct MdLayoutTests {
    /// The stand-in's long answer, read from the repository.
    private func longAnswer() throws -> String {
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
        return try String(contentsOf: root.appendingPathComponent("core/crates/copilot/tests/fixtures/long-answer.md"), encoding: .utf8)
    }

    @Test func proseSharesOneTextAndCodeRuleAndTableStandAlone() throws {
        let segments = MdLayout.segments(copilotMarkdown(text: try longAnswer()))
        let kinds = segments.map { s -> String in
            switch s {
            case .prose(let b): "prose(\(b.count))"
            case .code: "code"
            case .table: "table"
            case .rule: "rule"
            }
        }
        // Heading, paragraph, three numbered items, three bulleted (one
        // nested), the quote; then the code, the rule, the last line.
        #expect(kinds == ["prose(9)", "code", "rule", "prose(1)"])
        let table = MdLayout.segments(copilotMarkdown(text: "Before\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\nAfter"))
        #expect(table.count == 3)
        if case .table = table[1] {} else { Issue.record("the table is not on its own") }
    }

    @Test func theTextIsWhatASelectionCopies() throws {
        guard case .prose(let blocks) = MdLayout.segments(copilotMarkdown(text: try longAnswer())).first else {
            Issue.record("no prose first")
            return
        }
        #expect(MdLayout.plainText(blocks) == """
        Harbour Lights
        Harbour Lights is a story about a lighthouse keeper who writes down every ship that passes. Over many winters the notes become a record of the whole coast.
        1.\tOpen Files and choose Documents.
        2.\tPick a file and press Share to send it.
        3.\tThe rest is in the Documents folder.
        •\tNotes are kept in Notes
        ◦\teach in a folder of its own
        •\tOld notes are deleted kept
        The keeper wrote by lamplight, one line for each ship, and never missed a night.
        """)
    }

    @Test func markersCitationsAndLineBreaks() {
        func item(_ number: UInt64?, _ checked: Bool?, depth: UInt8) -> MdBlock {
            MdBlock(kind: .item(number: number, checked: checked), spans: [], depth: depth, quote: false, rows: [])
        }
        #expect(MdLayout.marker(item(3, nil, depth: 1)) == "3.")
        #expect(MdLayout.marker(item(nil, true, depth: 1)) == "☑")
        #expect(MdLayout.marker(item(nil, false, depth: 1)) == "☐")
        #expect(MdLayout.marker(item(nil, nil, depth: 1)) == "•")
        #expect(MdLayout.marker(item(nil, nil, depth: 2)) == "◦")
        let para = MdBlock(kind: .paragraph, spans: [], depth: 0, quote: false, rows: [])
        #expect(MdLayout.marker(para) == nil)
        let cite = MdSpan(text: "2", bold: false, italic: false, code: false, strike: false, link: "", cite: 2)
        #expect(MdLayout.text(cite) == " \u{2009}2\u{2009}")
        let broken = MdSpan(text: "one\ntwo", bold: false, italic: false, code: false, strike: false, link: "", cite: 0)
        #expect(MdLayout.text(broken) == "one\u{2028}two")
    }
}
