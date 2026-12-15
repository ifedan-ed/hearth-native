// What the editor does to lines, apart from drawing them: new lines and
// what Return continues, the format sheet's styles and lists, indenting,
// the markers lists show (bullets, numbers), tables' rows and columns.
// Pure functions over the core's NoteLine, so they are tested on Linux.

import Foundation
import HearthCore

extension NoteLine {
    /// A line the editor made: nothing carried, no file, no table.
    public static func make(_ kind: NoteLineKind, runs: [NoteRun] = [], level: UInt8 = 1, depth: UInt32 = 0,
                            quote: UInt32 = 0, checked: Bool = false, src: String = "", name: String = "",
                            table: [[NoteCell]] = []) -> NoteLine {
        NoteLine(kind: kind, level: level, depth: depth, cont: false, quote: quote, checked: checked, runs: runs,
                 src: src, name: name, language: "", table: table, text: "", carry: "")
    }

    /// The line's words, without marks.
    public var plain: String { runs.map(\.text).joined() }

    /// A list's item (bulleted, numbered or a checklist's), not a further
    /// paragraph of one.
    public var isItem: Bool {
        !cont && (kind == .bullet || kind == .numbered || kind == .task)
    }

    /// A line that is one thing drawn whole (a picture, a file, a drawing,
    /// a table, a rule, something shown but not edited), not text.
    public var isBlock: Bool {
        switch kind {
        case .paragraph, .heading, .bullet, .numbered, .task, .code, .markdown: false
        case .rule, .table, .image, .attachment, .ink, .sketch, .other: true
        }
    }
}

extension NoteRun {
    /// Plain text with no marks.
    public static func plain(_ text: String) -> NoteRun {
        NoteRun(text: text, bold: false, italic: false, underline: false, strike: false, code: false,
                highlight: false, link: "", chip: "", extra: "")
    }
}

/// A style of the format sheet's top rows (Apple Notes' Title, Heading,
/// Subheading, Body, Monostyled).
public enum NoteTextStyle: String, CaseIterable, Sendable {
    case title, heading, subheading, body, mono

    /// Its name on the sheet.
    public var label: String {
        switch self {
        case .title: "Title"
        case .heading: "Heading"
        case .subheading: "Subheading"
        case .body: "Body"
        case .mono: "Monostyled"
        }
    }

    /// The style a line has now.
    public static func of(_ line: NoteLine) -> NoteTextStyle? {
        switch line.kind {
        case .heading: line.level <= 1 ? .title : line.level == 2 ? .heading : .subheading
        case .code: .mono
        case .paragraph: .body
        default: nil
        }
    }
}

/// A list of the format sheet and the bar (bulleted, numbered, checklist).
public enum NoteListStyle: String, CaseIterable, Sendable {
    case bullet, numbered, checklist

    var kind: NoteLineKind {
        switch self {
        case .bullet: .bullet
        case .numbered: .numbered
        case .checklist: .task
        }
    }
}

/// The line operations.
public enum NoteLines {
    /// The deepest list level offered (the web's lists nest further, and
    /// are kept as they are).
    public static let maxDepth: UInt32 = 8

    /// The line Return makes after `line`: the same list's next item
    /// (unticked), body after a heading, else the same kind of line, in
    /// the same quote.
    public static func next(after line: NoteLine) -> NoteLine {
        switch line.kind {
        case .bullet, .numbered, .task:
            if line.cont { return .make(.paragraph, quote: line.quote) }
            return .make(line.kind, depth: line.depth, quote: line.quote)
        case .code:
            return .make(.code)
        default:
            return .make(.paragraph, quote: line.quote)
        }
    }

    /// Return on an empty item leaves the list one level: an item nested
    /// deeper moves out a level, a top item becomes body text. Nil when
    /// Return should make a new line instead.
    public static func leaving(_ line: NoteLine) -> NoteLine? {
        guard line.isItem, line.plain.isEmpty else { return nil }
        var l = line
        if l.depth > 1 {
            l.depth -= 1
        } else {
            l = .make(.paragraph, runs: [], quote: line.quote)
        }
        return l
    }

    /// A line in a text style (keeps its words; a list's item leaves its
    /// list).
    public static func styled(_ line: NoteLine, _ style: NoteTextStyle) -> NoteLine {
        guard !line.isBlock else { return line }
        var l = line
        l.depth = 0
        l.cont = false
        l.checked = false
        switch style {
        case .title: l.kind = .heading; l.level = 1
        case .heading: l.kind = .heading; l.level = 2
        case .subheading: l.kind = .heading; l.level = 3
        case .body: l.kind = .paragraph
        case .mono: l.kind = .code
        }
        if l.kind != line.kind { l.carry = "" }
        return l
    }

    /// A list turned on for a line, or off when the line is already in
    /// that list (the bar's buttons toggle, as Apple Notes' do).
    public static func toggled(_ line: NoteLine, _ list: NoteListStyle) -> NoteLine {
        guard !line.isBlock else { return line }
        var l = line
        if line.kind == list.kind && !line.cont {
            l.kind = .paragraph
            l.depth = 0
        } else {
            l.kind = list.kind
            l.depth = max(1, line.isItem ? line.depth : 1)
            l.checked = false
        }
        l.cont = false
        l.carry = ""
        return l
    }

    /// One level deeper (`by` 1) or out (`by` -1); only a list's items
    /// move. Nil when nothing changes.
    public static func indented(_ line: NoteLine, by step: Int) -> NoteLine? {
        guard line.isItem else { return nil }
        let depth = Int(line.depth) + step
        guard depth >= 1, depth <= Int(maxDepth) else { return nil }
        var l = line
        l.depth = UInt32(depth)
        return l
    }

    /// A checklist's tick turned.
    public static func ticked(_ line: NoteLine) -> NoteLine {
        var l = line
        l.checked.toggle()
        return l
    }

    /// The quote turned on (one level) or off.
    public static func quoted(_ line: NoteLine) -> NoteLine {
        var l = line
        l.quote = line.quote > 0 ? 0 : 1
        return l
    }

    // MARK: Markers

    /// What each line shows before its words: "•" for a bulleted item,
    /// "3." for the third of a numbered list, nil otherwise (a
    /// checklist's circle is drawn, not written). A list's count starts
    /// again after a line that is not in it, and per level.
    public static func markers(_ lines: [NoteLine]) -> [String?] {
        var counts: [UInt32: Int] = [:]
        var kinds: [UInt32: NoteLineKind] = [:]
        var out: [String?] = []
        out.reserveCapacity(lines.count)
        for line in lines {
            let inList = line.kind == .bullet || line.kind == .numbered || line.kind == .task
            guard inList else {
                counts = [:]
                kinds = [:]
                out.append(nil)
                continue
            }
            if line.cont {
                out.append(nil)
                continue
            }
            // Deeper levels start again under each item.
            for d in counts.keys where d > line.depth {
                counts[d] = nil
                kinds[d] = nil
            }
            if kinds[line.depth] != line.kind { counts[line.depth] = 0 }
            kinds[line.depth] = line.kind
            let n = (counts[line.depth] ?? 0) + 1
            counts[line.depth] = n
            switch line.kind {
            case .bullet: out.append("•")
            case .numbered: out.append("\(n).")
            default: out.append(nil)
            }
        }
        return out
    }

    // MARK: Tables

    /// A new table: two columns, two rows, no header (Apple Notes' new
    /// table).
    public static func newTable() -> NoteLine {
        let cell = NoteCell(header: false, runs: [])
        return .make(.table, table: [[cell, cell], [cell, cell]])
    }

    /// A table with a cell's text set.
    public static func table(_ line: NoteLine, row: Int, column: Int, text: String) -> NoteLine {
        guard line.table.indices.contains(row), line.table[row].indices.contains(column) else { return line }
        var l = line
        let old = l.table[row][column]
        // The cell's marks stay when it holds one run (the usual case).
        var run = old.runs.count == 1 ? old.runs[0] : NoteRun.plain("")
        run.text = text
        l.table[row][column] = NoteCell(header: old.header, runs: text.isEmpty ? [] : [run], align: old.align)
        return l
    }

    /// A table with an empty row after `row` (at the end when nil), each
    /// cell aligned as its column (the first row's cell above it).
    public static func addingRow(_ line: NoteLine, after row: Int? = nil) -> NoteLine {
        var l = line
        let first = l.table.first ?? []
        let at = min((row ?? l.table.count - 1) + 1, l.table.count)
        l.table.insert(first.isEmpty ? [NoteCell(header: false, runs: [])] : first.map { NoteCell(header: false, runs: [], align: $0.align) }, at: at)
        return l
    }

    /// A table with an empty column after `column` (at the end when nil),
    /// with no alignment of its own.
    public static func addingColumn(_ line: NoteLine, after column: Int? = nil) -> NoteLine {
        var l = line
        for r in l.table.indices {
            let at = min((column ?? l.table[r].count - 1) + 1, l.table[r].count)
            l.table[r].insert(NoteCell(header: l.table[r].first?.header ?? false, runs: []), at: at)
        }
        return l
    }

    /// A table without a row (nil when it is the last one: the table goes
    /// as a whole instead).
    public static func removingRow(_ line: NoteLine, _ row: Int) -> NoteLine? {
        guard line.table.count > 1, line.table.indices.contains(row) else { return nil }
        var l = line
        l.table.remove(at: row)
        return l
    }

    /// A table without a column (nil when it is the last one).
    public static func removingColumn(_ line: NoteLine, _ column: Int) -> NoteLine? {
        guard (line.table.first?.count ?? 0) > 1 else { return nil }
        var l = line
        for r in l.table.indices where l.table[r].indices.contains(column) {
            l.table[r].remove(at: column)
        }
        return l
    }
}
