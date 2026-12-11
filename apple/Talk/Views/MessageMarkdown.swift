// A message's words drawn from the core's blocks (TalkKit's MessageBlock:
// Hearth's docs/talk-markdown.md read once for both apps): paragraphs,
// headings, lists with their marks and tasks' boxes, quotes behind a bar,
// code in its own box with Copy code, rules and tables. Everything is
// SwiftUI's own text and stacks: the system's text sizes, selection of
// nothing, VoiceOver reading what is there.
//
// The time and ticks stand at the end of the last line when the message
// ends in words (the same words in clear reserve their room, so the line
// wraps around them); under a block that is not words (code, a table, a
// rule) they have a line of their own.

import HearthKit
import SwiftUI
import TalkKit
import UIKit

struct MessageBlocks<Meta: View>: View {
    let blocks: [MessageBlock]
    let own: Bool
    /// The whole message in italics (a bot's refusal).
    var italic = false
    /// The words the meta takes room for at the end of the last line.
    let reserve: String
    @ViewBuilder let meta: () -> Meta
    @Environment(\.colours) private var colours

    /// The gap between two blocks: a blank line's worth, less between a
    /// list's own items.
    private static func gap(_ above: MessageBlock, _ below: MessageBlock) -> CGFloat {
        if case .item = below.kind, above.depth > 0 { return 3 }
        if below.depth > 0, above.depth > 0 { return 3 }
        return 8
    }

    private var endsInWords: Bool {
        switch blocks.last?.kind {
        case .paragraph, .item, .heading: true
        default: false
        }
    }

    var body: some View {
        ZStack(alignment: .bottomTrailing) {
            WidestColumn {
                ForEach(Array(blocks.enumerated()), id: \.offset) { i, block in
                    let above = i > 0 ? blocks[i - 1] : nil
                    let top = above.map { Self.gap($0, block) } ?? 0
                    // A quote's bar runs through the gap between two of
                    // its blocks, and stops where the quote does.
                    let inQuote = min(block.quote, above?.quote ?? 0)
                    BlockView(block: block, own: own, italic: italic,
                              reserve: i == blocks.count - 1 && endsInWords ? reserve : nil)
                        .padding(.top, inQuote > 0 ? top : 0)
                        .quoted(block.quote, bar: Color(colours.accent).opacity(0.7))
                        .padding(.top, inQuote > 0 ? 0 : top)
                        // A rule, and code's box, are as wide as the words
                        // around them (code asks for its own width first).
                        .layoutValue(key: WidestColumn.Fills.self, value: block.kind == .rule || block.kind == .code)
                }
                if !endsInWords {
                    // The meta's own line.
                    Text(verbatim: reserve).font(.caption2).hidden().padding(.top, 2).accessibilityHidden(true)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                }
            }
            meta().offset(y: 2)
        }
        // A link's colour is the text's tint: the text's own colour
        // (underlined) in one's own bubble, the accent in the others'.
        .tint(own ? TalkTheme.ownText : Color(colours.accent))
    }
}

private extension View {
    /// As wide as itself, at most the room, and exactly as tall as itself,
    /// scrolling sideways inside when it is wider than the room
    /// (SidewaysFit: the size is read from the content, never from the
    /// scroll view, which takes whatever height it is offered).
    func scrollingSideways() -> some View {
        SidewaysFit {
            hidden()
            ScrollView(.horizontal, showsIndicators: false) { self }
                .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        }
    }

    /// The bars of `depth` quotes at the leading edge.
    @ViewBuilder func quoted(_ depth: Int, bar: Color) -> some View {
        if depth > 0 {
            padding(.leading, CGFloat(depth) * 11)
                .overlay(alignment: .leading) {
                    HStack(spacing: 8) {
                        ForEach(0..<depth, id: \.self) { _ in Capsule().fill(bar).frame(width: 3) }
                    }
                }
        } else {
            self
        }
    }
}

/// One block.
private struct BlockView: View {
    let block: MessageBlock
    let own: Bool
    let italic: Bool
    /// The clear words after the block's last line (the meta's room).
    let reserve: String?
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize
    /// A list's indentation per level, growing with the text.
    @ScaledMetric(relativeTo: .body) private var indent: CGFloat = 20

    var body: some View {
        switch block.kind {
        case .paragraph:
            words(.body).padding(.leading, CGFloat(block.depth) * indent)
        case .heading(let level):
            words(Self.heading(level))
        case .item(let number, let checked):
            HStack(alignment: .firstTextBaseline, spacing: 0) {
                mark(number: number, checked: checked).frame(width: indent, alignment: .leading)
                words(.body)
            }
            .padding(.leading, CGFloat(max(0, block.depth - 1)) * indent)
        case .code:
            CodeBlock(text: block.text, own: own)
        case .rule:
            Rectangle().fill(TalkTheme.line).frame(height: 1).frame(maxWidth: .infinity).padding(.vertical, 3)
                .accessibilityHidden(true)
        case .table:
            TableBlock(rows: block.rows, aligns: block.aligns, own: own)
        }
    }

    /// The meta's font, as large as the meta grows (MessageView.meta stops
    /// at the largest ordinary size): its room after the words is the
    /// meta's own width.
    private var metaFont: Font {
        let size = UIContentSizeCategory(min(typeSize, .xxxLarge))
        let point = UIFont.preferredFont(forTextStyle: .caption2, compatibleWith: UITraitCollection(preferredContentSizeCategory: size)).pointSize
        return .system(size: point).monospacedDigit()
    }

    /// "#" a step over the words, "##" half a step, the rest the words'
    /// size in semibold (docs/talk-markdown.md, in the system's styles).
    private static func heading(_ level: Int) -> Font {
        switch level {
        case 1: .title2.weight(.semibold)
        case 2: .title3.weight(.semibold)
        default: .body.weight(.semibold)
        }
    }

    /// The block's words, the meta's room after them.
    private func words(_ base: Font) -> some View {
        let text = Text(MessageRuns.attributed(block.spans, base: base, underlineLinks: own,
                                               code: own ? TalkTheme.quoteOwn : TalkTheme.quoteOther))
        let whole = reserve.map { text + Text(verbatim: "   " + $0).font(metaFont).foregroundColor(.clear) } ?? text
        return whole
            .font(base)
            .italic(italic)
            .fixedSize(horizontal: false, vertical: true)
    }

    /// An item's mark: its number, a task's box, or a bullet.
    @ViewBuilder private func mark(number: UInt64?, checked: Bool?) -> some View {
        if let checked {
            TaskBox(checked: checked, accent: Color(colours.accent))
                .accessibilityLabel(checked ? "Done" : "Not done")
        } else if let number {
            Text(verbatim: "\(number).").font(.body.monospacedDigit()).fixedSize()
        } else {
            Text(verbatim: "•").font(.body)
        }
    }
}

/// A task's box: empty, or filled with the accent and ticked. It only
/// shows (as on the web): it cannot be pressed.
private struct TaskBox: View {
    let checked: Bool
    let accent: Color
    @ScaledMetric(relativeTo: .body) private var side: CGFloat = 15

    var body: some View {
        ZStack {
            if checked {
                RoundedRectangle(cornerRadius: 3.5).fill(accent)
                TickShape(double: false)
                    .stroke(.white, style: StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round))
                    .padding(side * 0.2)
            } else {
                RoundedRectangle(cornerRadius: 3.5).strokeBorder(.secondary, lineWidth: 1.5)
            }
        }
        .frame(width: side, height: side)
        // On the first line's baseline, a little under the box's foot.
        .alignmentGuide(.firstTextBaseline) { $0[.bottom] - side * 0.12 }
    }
}

/// A code block: its text as typed in a box of its own, which scrolls
/// sideways when a line is wider than the bubble, with Copy code (the
/// code alone goes to the clipboard). Nothing is highlighted and the
/// language is not shown, as on the web. A long block is drawn whole: a
/// box that scrolls down inside the chat's own scrolling is hard to use
/// with a finger.
private struct CodeBlock: View {
    let text: String
    let own: Bool
    @State private var copied = false
    /// The button's side: a finger's target, growing with the text.
    @ScaledMetric(relativeTo: .callout) private var button: CGFloat = 40

    var body: some View {
        // The code in its own column, the button in the next: a long line
        // scrolls under nothing.
        HStack(alignment: .top, spacing: 0) {
            code.scrollingSideways()
                .frame(maxWidth: .infinity, alignment: .leading)
            Button {
                UIPasteboard.general.string = text
                copied = true
            } label: {
                HearthIcon(name: copied ? "ic_selected" : "ic_copy", size: 18)
                    .foregroundStyle(.secondary)
                    .frame(width: button, height: button)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(copied ? "Copied" : "Copy code")
            .accessibilityIdentifier("code.copy")
            .task(id: copied) {
                guard copied else { return }
                try? await Task.sleep(for: .seconds(1.5))
                copied = false
            }
        }
        .background(own ? TalkTheme.quoteOwn : TalkTheme.quoteOther, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("code.block")
    }

    /// The code on lines as long as typed.
    private var code: some View {
        Text(verbatim: text)
            .font(.callout.monospaced())
            .fixedSize()
            .padding(.leading, 10)
            .padding(.vertical, 9)
            .padding(.trailing, 2)
    }
}

/// A table: its head in semibold, a hairline under each row, each column
/// as wide as its widest cell (a cell's words wrap past 240 points) and
/// aligned as typed. Wider than the bubble, it scrolls sideways inside it.
private struct TableBlock: View {
    let rows: [[[MessageSpan]]]
    let aligns: [MessageAlign]
    let own: Bool
    /// The widest a cell's words run before they wrap.
    @ScaledMetric(relativeTo: .subheadline) private var widest: CGFloat = 240

    var body: some View {
        grid.scrollingSideways()
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("table")
    }

    private var grid: some View {
        Grid(alignment: .topLeading, horizontalSpacing: 0, verticalSpacing: 0) {
            ForEach(Array(rows.enumerated()), id: \.offset) { r, row in
                if r > 0 {
                    Rectangle().fill(TalkTheme.line).frame(height: 1).gridCellUnsizedAxes(.horizontal)
                }
                GridRow {
                    ForEach(Array(row.enumerated()), id: \.offset) { c, cell in
                        let base: Font = r == 0 ? .subheadline.weight(.semibold) : .subheadline
                        Text(MessageRuns.attributed(cell, base: base, underlineLinks: own,
                                                    code: own ? TalkTheme.quoteOwn : TalkTheme.quoteOther))
                            .font(base)
                            .multilineTextAlignment(lines(c))
                            .frame(maxWidth: widest, alignment: side(c))
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 7)
                            .gridColumnAlignment(column(c))
                    }
                }
            }
        }
        .fixedSize()
        .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(TalkTheme.line, lineWidth: 1))
    }

    private func align(_ column: Int) -> MessageAlign { column < aligns.count ? aligns[column] : .start }

    private func lines(_ c: Int) -> TextAlignment {
        switch align(c) {
        case .center: .center
        case .right: .trailing
        default: .leading
        }
    }

    private func side(_ c: Int) -> Alignment {
        switch align(c) {
        case .center: .center
        case .right: .trailing
        default: .leading
        }
    }

    private func column(_ c: Int) -> HorizontalAlignment {
        switch align(c) {
        case .center: .center
        case .right: .trailing
        default: .leading
        }
    }
}

/// Styled runs as SwiftUI's attributed text.
enum MessageRuns {
    /// `spans` with their styles on `base`: bold in semibold (as the
    /// web's 600), code in the system's monospaced face on a wash, a link
    /// a link (a tap opens it through the chat's openURL, MessageLinks).
    static func attributed(_ spans: [MessageSpan], base: Font, underlineLinks: Bool, code: Color) -> AttributedString {
        var out = AttributedString()
        for span in spans {
            var run = AttributedString(span.code ? span.text : breakable(span.text))
            // The font is set on every run: a run's own font wins over
            // the Text's, and a run without one drew in the body's.
            var font = span.code ? base.monospaced() : base
            if span.bold { font = font.weight(.semibold) }
            if span.italic { font = font.italic() }
            run.swiftUI.font = font
            if span.code { run.swiftUI.backgroundColor = code }
            if span.strike { run.swiftUI.strikethroughStyle = .single }
            if let url = span.link?.url {
                run.link = url
                if underlineLinks { run.swiftUI.underlineStyle = .single }
            }
            out += run
        }
        return out
    }

    /// A word longer than this may break after any of its letters.
    private static let longWord = 24

    /// `text` with a zero-width space after each letter of its long words
    /// (an address, a key), so a line breaks inside them where it ends.
    /// Text alone breaks such a word with a hyphen, which reads as part
    /// of an address. Only the drawing has them: copying takes the
    /// message's own text.
    static func breakable(_ text: String) -> String {
        guard text.count > longWord else { return text }
        var out = ""
        for word in text.split(omittingEmptySubsequences: false, whereSeparator: \.isWhitespace) {
            let end = word.endIndex < text.endIndex ? String(text[word.endIndex]) : ""
            out += word.count > longWord ? word.map(String.init).joined(separator: "\u{200B}") : String(word)
            out += end
        }
        return out
    }
}

/// Its first subview's own size, no wider than offered, given to the
/// second: a sideways scroll view sized by its content (the first, a
/// hidden copy), the same whatever height the row is measured with.
private struct SidewaysFit: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard let content = subviews.first else { return .zero }
        let own = content.sizeThatFits(.unspecified)
        return CGSize(width: min(own.width, proposal.width ?? own.width), height: own.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for view in subviews {
            view.place(at: bounds.origin, anchor: .topLeading, proposal: ProposedViewSize(bounds.size))
        }
    }
}
