// An answer's Markdown as the core parsed it (MdBlock): paragraphs,
// headings, list items with their markers and depth, quotes with a bar,
// code in a soft box that scrolls sideways, rules and tables. Citations
// are small numbers in the text that open their source.

import HearthCore
import HearthKit
import SwiftUI

/// What a tap in an answer's text does.
struct MdActions {
    /// A citation's number.
    let cite: (Int) -> Void
    /// A link.
    let link: (String) -> Void
}

/// The blocks, one under the other.
struct MdBlocksView: View {
    let blocks: [MdBlock]
    let actions: MdActions
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(Array(blocks.enumerated()), id: \.offset) { _, b in block(b) }
        }
        // Citations and links come through as URLs of the app's own.
        .environment(\.openURL, OpenURLAction { url in
            if url.scheme == "hearth-cite", let n = Int(url.host() ?? "") {
                actions.cite(n)
            } else {
                actions.link(url.absoluteString)
            }
            return .handled
        })
    }

    @ViewBuilder private func block(_ b: MdBlock) -> some View {
        let indent = CGFloat(max(Int(b.depth), 1) - 1) * 18
        Group {
            switch b.kind {
            case .paragraph:
                Text(attributed(b.spans)).padding(.leading, b.depth > 0 ? indent + 22 : 0)
            case .heading(let level):
                Text(attributed(b.spans)).font(level == 1 ? .title2.bold() : level == 2 ? .title3.bold() : .headline)
            case .item(let number, let checked):
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(marker(b, number: number, checked: checked)).frame(minWidth: 16, alignment: .leading)
                    Text(attributed(b.spans))
                }
                .padding(.leading, indent)
            case .code:
                ScrollView(.horizontal, showsIndicators: false) {
                    Text(b.spans.map(\.text).joined()).font(.body.monospaced()).fixedSize().padding(12)
                }
                .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 12))
            case .rule:
                Divider().padding(.vertical, 4)
            case .table:
                table(b)
            }
        }
        .padding(.leading, b.quote ? 12 : 0)
        .overlay(alignment: .leading) {
            if b.quote { Rectangle().fill(Color(colours.border)).frame(width: 3) }
        }
        .textSelection(.enabled)
    }

    private func marker(_ b: MdBlock, number: UInt64?, checked: Bool?) -> String {
        if let checked { return checked ? "☑" : "☐" }
        if let number { return "\(number)." }
        return Int(b.depth) % 2 == 1 ? "•" : "◦"
    }

    /// A table: the header row bold, scrolled sideways when wide.
    private func table(_ b: MdBlock) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 6) {
                ForEach(Array(b.rows.enumerated()), id: \.offset) { i, row in
                    GridRow {
                        ForEach(Array(row.cells.enumerated()), id: \.offset) { _, cell in
                            Text(attributed(cell.spans)).fontWeight(i == 0 ? .semibold : nil)
                        }
                    }
                    if i < b.rows.count - 1 { Divider() }
                }
            }
            .font(.callout)
        }
    }

    /// The spans as styled text; citations as small numbers in the
    /// accent's soft fill, links underlined.
    private func attributed(_ spans: [MdSpan]) -> AttributedString {
        var out = AttributedString()
        for s in spans {
            if s.cite > 0 {
                var c = AttributedString("\u{2009}\(s.cite)\u{2009}")
                c.font = .caption.weight(.medium)
                c.backgroundColor = Color(colours.accentSoft)
                c.foregroundColor = Color(colours.accentSoftText)
                c.link = URL(string: "hearth-cite://\(s.cite)")
                out += AttributedString(" ") + c
                continue
            }
            var a = AttributedString(s.text)
            var font = Font.body
            if s.bold { font = font.weight(.semibold) }
            if s.italic { font = font.italic() }
            if s.code {
                font = .body.monospaced()
                a.backgroundColor = Color(colours.fill)
            }
            a.font = font
            if s.strike { a.strikethroughStyle = .single }
            if !s.link.isEmpty, let url = URL(string: s.link) {
                a.link = url
                a.underlineStyle = .single
            }
            out += a
        }
        return out
    }
}
