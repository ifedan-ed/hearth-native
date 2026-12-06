// How an answer's Markdown blocks (the core's MdBlock) are laid out as
// selectable text on iPhone and iPad. A run of prose blocks (paragraphs,
// headings, list items, quotes) becomes one text, so a selection drawn
// with the system's handles crosses its paragraphs, lists and quotes as
// it does in any iOS text; a code block, a table and a rule each stand
// alone, as they are drawn apart (a code block scrolls sideways, a table
// is a grid). The view turns each text's blocks into styled text; the
// characters of that text are the ones written here, so what a person
// copies is exactly what `plainText` says (the tests hold it to that).

import HearthCore

/// A piece of an answer as drawn: a run of prose, or a block on its own.
public enum MdSegment {
    /// Paragraphs, headings, list items and quotes, one after another.
    case prose([MdBlock])
    /// A code block.
    case code(MdBlock)
    /// A table.
    case table(MdBlock)
    /// A rule.
    case rule
}

public enum MdLayout {
    /// The blocks grouped as drawn, in their order.
    public static func segments(_ blocks: [MdBlock]) -> [MdSegment] {
        var out: [MdSegment] = []
        var prose: [MdBlock] = []
        func endProse() {
            if !prose.isEmpty { out.append(.prose(prose)) }
            prose = []
        }
        for b in blocks {
            switch b.kind {
            case .paragraph, .heading, .item:
                prose.append(b)
            case .code:
                endProse()
                out.append(.code(b))
            case .table:
                endProse()
                out.append(.table(b))
            case .rule:
                endProse()
                out.append(.rule)
            }
        }
        endProse()
        return out
    }

    /// A list item's marker: its box, its number, or a bullet that
    /// alternates with the depth; nil for any other block.
    public static func marker(_ b: MdBlock) -> String? {
        guard case .item(let number, let checked) = b.kind else { return nil }
        if let checked { return checked ? "☑" : "☐" }
        if let number { return "\(number)." }
        return Int(b.depth) % 2 == 1 ? "•" : "◦"
    }

    /// What a citation span reads as: its number between thin spaces,
    /// after a space, so the chip stands apart from the word before it.
    public static func citation(_ n: UInt32) -> (gap: String, chip: String) {
        (" ", "\u{2009}\(n)\u{2009}")
    }

    /// A span's own characters. A line break inside a block is the
    /// Unicode line separator, so it breaks the line without starting a
    /// new paragraph (the spacing between blocks stays between blocks).
    public static func text(_ s: MdSpan) -> String {
        if s.cite > 0 {
            let c = citation(s.cite)
            return c.gap + c.chip
        }
        return s.text.replacingOccurrences(of: "\n", with: "\u{2028}")
    }

    /// The text of a run of prose as the selectable view holds it: each
    /// block on a paragraph of its own, a list item's marker and a tab
    /// before its words.
    public static func plainText(_ blocks: [MdBlock]) -> String {
        blocks.map { b in
            let words = b.spans.map(text).joined()
            return marker(b).map { $0 + "\t" + words } ?? words
        }
        .joined(separator: "\n")
    }
}
