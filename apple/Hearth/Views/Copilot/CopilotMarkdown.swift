// An answer's Markdown as the core parsed it (MdBlock): paragraphs,
// headings, list items with their markers and depth, quotes with a bar,
// code in a soft box that scrolls sideways, rules and tables. Citations
// are small numbers in the text that open their source.
//
// Two ways of drawing the same blocks. While an answer is being written
// it is SwiftUI text, block by block: each new word only changes the
// last block's text. Once it is done (and on iPhone and iPad only), it is
// drawn as selectable text (CopilotSelectableText.swift): a press and a
// drag select words across the answer with the system's handles and its
// menu (Copy, Select All, Look Up, Translate, Share), as in any iOS text.
// SwiftUI's own text selection on iOS only copies a whole block. The Mac
// keeps SwiftUI's text, where selection works in place already.

import HearthCore
import HearthKit
import SwiftUI

/// What a tap in an answer's text does.
struct MdActions {
    /// A citation's number.
    let cite: (Int) -> Void
    /// A link.
    let link: (String) -> Void

    /// A tapped address: a citation's own (hearth-cite://N) or a link.
    func open(_ url: URL) {
        if url.scheme == MdStyle.citeScheme, let n = Int(url.host() ?? "") {
            cite(n)
        } else {
            link(url.absoluteString)
        }
    }
}

/// The blocks, one under the other.
struct MdBlocksView: View {
    let blocks: [MdBlock]
    let actions: MdActions
    /// Drawn as selectable text (a finished answer); false while it is
    /// written.
    var selectable = false

    var body: some View {
        #if os(iOS)
        if selectable {
            MdSelectableBlocks(blocks: blocks, actions: actions)
        } else {
            MdTextBlocks(blocks: blocks, actions: actions)
        }
        #else
        MdTextBlocks(blocks: blocks, actions: actions)
        #endif
    }
}

/// The measures and fonts of an answer's text, one place for both ways
/// of drawing it.
enum MdStyle {
    /// The scheme of a citation's address in the text.
    static let citeScheme = "hearth-cite"

    /// The font a block's text starts from.
    enum Base {
        case body
        case heading(UInt8)
        /// A table's cell; its header row bold.
        case cell(header: Bool)

        var font: Font {
            switch self {
            case .body: .body
            case .heading(let level): level == 1 ? .title2.bold() : level == 2 ? .title3.bold() : .headline
            case .cell(let header): header ? .callout.weight(.semibold) : .callout
            }
        }

        /// Already bold: a bold span keeps the base's weight.
        var bold: Bool {
            switch self {
            case .body: false
            case .heading: true
            case .cell(let header): header
            }
        }
    }

    static func base(_ b: MdBlock) -> Base {
        if case .heading(let level) = b.kind { return .heading(level) }
        return .body
    }

    /// The list markers' column: at least this wide, then this gap
    /// before the item's words.
    static let markerWidth: CGFloat = 16
    static let markerGap: CGFloat = 6
    /// Each level of a nested list.
    static let levelIndent: CGFloat = 18
    /// A quote's text from its bar, and the bar's width.
    static let quoteIndent: CGFloat = 12
    static let quoteBar: CGFloat = 3
    /// Between blocks.
    static let blockSpacing: CGFloat = 8
    /// A code block's text from its box's edge.
    static let codePadding: CGFloat = 12

    /// How far a list's level moves its text in.
    static func depthIndent(_ b: MdBlock) -> CGFloat {
        CGFloat(max(Int(b.depth), 1) - 1) * levelIndent
    }
}

/// The blocks as SwiftUI text: an answer being written, and every answer
/// on the Mac.
private struct MdTextBlocks: View {
    let blocks: [MdBlock]
    let actions: MdActions
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: MdStyle.blockSpacing) {
            ForEach(Array(blocks.enumerated()), id: \.offset) { _, b in block(b) }
        }
        // Citations and links come through as URLs of the app's own.
        .environment(\.openURL, OpenURLAction { url in
            actions.open(url)
            return .handled
        })
    }

    @ViewBuilder private func block(_ b: MdBlock) -> some View {
        let indent = MdStyle.depthIndent(b)
        Group {
            switch b.kind {
            case .paragraph:
                Text(attributed(b.spans, .body))
                    .padding(.leading, b.depth > 0 ? indent + MdStyle.markerWidth + MdStyle.markerGap : 0)
            case .heading(let level):
                Text(attributed(b.spans, .heading(level)))
            case .item:
                HStack(alignment: .firstTextBaseline, spacing: MdStyle.markerGap) {
                    Text(MdLayout.marker(b) ?? "").frame(minWidth: MdStyle.markerWidth, alignment: .leading)
                    Text(attributed(b.spans, .body))
                }
                .padding(.leading, indent)
            case .code:
                ScrollView(.horizontal, showsIndicators: false) {
                    Text(b.spans.map(\.text).joined()).font(.body.monospaced()).fixedSize().padding(MdStyle.codePadding)
                }
                .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 12))
            case .rule:
                Divider().padding(.vertical, 4)
            case .table:
                MdTable(block: b, actions: actions)
            }
        }
        .modifier(MdQuoteBar(quoted: b.quote))
        .textSelection(.enabled)
    }

    private func attributed(_ spans: [MdSpan], _ base: MdStyle.Base) -> AttributedString {
        MdAttributed.swiftUI(spans, base: base, colours: colours)
    }
}

/// A quoted block's bar on its leading side, its text indented from it.
struct MdQuoteBar: ViewModifier {
    let quoted: Bool
    @Environment(\.colours) private var colours

    func body(content: Content) -> some View {
        content
            .padding(.leading, quoted ? MdStyle.quoteIndent : 0)
            .overlay(alignment: .leading) {
                if quoted { Rectangle().fill(Color(colours.border)).frame(width: MdStyle.quoteBar) }
            }
    }
}

/// A table: the header row bold, scrolled sideways when wide. Each cell
/// copies as a whole (SwiftUI's selection) in both ways of drawing: a
/// grid of separate texts has no one text a selection could run across.
struct MdTable: View {
    let block: MdBlock
    let actions: MdActions
    @Environment(\.colours) private var colours

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 6) {
                ForEach(Array(block.rows.enumerated()), id: \.offset) { i, row in
                    GridRow {
                        ForEach(Array(row.cells.enumerated()), id: \.offset) { _, cell in
                            Text(MdAttributed.swiftUI(cell.spans, base: .cell(header: i == 0), colours: colours))
                        }
                    }
                    if i < block.rows.count - 1 { Divider() }
                }
            }
        }
        .textSelection(.enabled)
        .environment(\.openURL, OpenURLAction { url in
            actions.open(url)
            return .handled
        })
    }
}

/// The spans as SwiftUI's styled text.
enum MdAttributed {
    /// Citations as small numbers in the accent's soft fill, links
    /// underlined, the rest in `base`'s font made bold, italic or
    /// monospaced as the span says. (The font is set on every run, since
    /// a run's own font wins over the Text's: set on the Text alone, a
    /// heading or a table's header drew as plain body text.)
    static func swiftUI(_ spans: [MdSpan], base: MdStyle.Base, colours: HearthColours) -> AttributedString {
        var out = AttributedString()
        for s in spans {
            if s.cite > 0 {
                let parts = MdLayout.citation(s.cite)
                var c = AttributedString(parts.chip)
                c.font = .caption.weight(.medium)
                c.backgroundColor = Color(colours.accentSoft)
                c.foregroundColor = Color(colours.accentSoftText)
                c.link = URL(string: "\(MdStyle.citeScheme)://\(s.cite)")
                out += AttributedString(parts.gap) + c
                continue
            }
            var a = AttributedString(s.text)
            var font = base.font
            if s.bold, !base.bold { font = font.weight(.semibold) }
            if s.italic { font = font.italic() }
            if s.code {
                font = font.monospaced()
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
