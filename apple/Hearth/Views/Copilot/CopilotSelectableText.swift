// A finished answer, and each question, as selectable text on iPhone and
// iPad: an iOS text view (read-only, selectable, not scrolling, as tall
// as its text) given styled text made from the same Markdown blocks as
// the SwiftUI drawing (CopilotMarkdown.swift), so a press and a drag
// select words in place with the system's handles, across the lines and
// paragraphs of the answer, and its menu offers Copy, Select All, Look
// Up, Translate and Share. Links and citations open with a tap.
//
// The text looks as SwiftUI's does: the same text styles at the person's
// text size, the same indents for lists and quotes, the same colours in
// light and dark. MdLayout (HearthKit) decides which blocks share one
// text and what characters it holds.

#if os(iOS)
import HearthCore
import HearthKit
import SwiftUI
import UIKit

/// A finished answer's blocks: each run of prose one selectable text; a
/// code block its own, scrolled sideways in its box; a table as SwiftUI
/// draws it (each cell copies whole, MdTable); a rule.
struct MdSelectableBlocks: View {
    let blocks: [MdBlock]
    let actions: MdActions
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let make = MdUIText(colours: colours, typeSize: typeSize)
        VStack(alignment: .leading, spacing: MdStyle.blockSpacing) {
            ForEach(Array(MdLayout.segments(blocks).enumerated()), id: \.offset) { _, segment in
                switch segment {
                case .prose(let prose):
                    let made = make.prose(prose)
                    SelectableText(text: made.text, quotes: made.quotes, colours: colours, actions: actions,
                                   identifier: "copilot.answer.text")
                case .code(let b):
                    ScrollView(.horizontal, showsIndicators: false) {
                        SelectableText(text: make.code(b), colours: colours, actions: actions, identifier: "copilot.answer.code")
                            .padding(MdStyle.codePadding)
                    }
                    .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 12))
                    .modifier(MdQuoteBar(quoted: b.quote))
                case .table(let b):
                    MdTable(block: b, actions: actions).modifier(MdQuoteBar(quoted: b.quote))
                case .rule:
                    Divider().padding(.vertical, 4)
                }
            }
        }
    }
}

/// A question as selectable text, as wide as its longest line.
struct SelectableQuestion: View {
    let text: String
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        SelectableText(text: MdUIText(colours: colours, typeSize: typeSize).plain(text), colours: colours,
                       identifier: "copilot.question", hugs: true)
    }
}

/// UIKit's styled text for the blocks, in the fonts SwiftUI's text styles
/// give at `typeSize`.
struct MdUIText {
    let colours: HearthColours
    let typeSize: DynamicTypeSize

    /// A run of prose, and where its quoted paragraphs are (for their
    /// bars).
    func prose(_ blocks: [MdBlock]) -> (text: NSAttributedString, quotes: [NSRange]) {
        let out = NSMutableAttributedString()
        var quotes: [NSRange] = []
        for (i, b) in blocks.enumerated() {
            let start = out.length
            let base = MdStyle.base(b)
            let style = paragraph(b, last: i == blocks.count - 1)
            if let marker = MdLayout.marker(b) {
                out.append(NSAttributedString(string: marker + "\t", attributes: [.font: font(.body), .foregroundColor: UIColor.label]))
            }
            for s in b.spans { out.append(span(s, base: base)) }
            let range = NSRange(location: start, length: out.length - start)
            out.addAttribute(.paragraphStyle, value: style, range: range)
            if b.quote { quotes.append(range) }
            if i < blocks.count - 1 {
                out.append(NSAttributedString(string: "\n", attributes: [.paragraphStyle: style, .font: font(.body)]))
            }
        }
        return (out, quotes)
    }

    /// A code block's text, in the body's size, monospaced.
    func code(_ b: MdBlock) -> NSAttributedString {
        NSAttributedString(string: b.spans.map(\.text).joined(), attributes: [
            .font: UIFont.monospacedSystemFont(ofSize: font(.body).pointSize, weight: .regular),
            .foregroundColor: UIColor.label,
        ])
    }

    /// Words in the body's font.
    func plain(_ text: String) -> NSAttributedString {
        NSAttributedString(string: text, attributes: [.font: font(.body), .foregroundColor: UIColor.label])
    }

    /// A block's indents: its depth in lists, a quote's, and a list item's
    /// marker column (as wide as its marker, at least MdStyle's), with a
    /// tab stop where the item's words start.
    private func paragraph(_ b: MdBlock, last: Bool) -> NSParagraphStyle {
        let p = NSMutableParagraphStyle()
        let lead = (b.quote ? MdStyle.quoteIndent : 0) + MdStyle.depthIndent(b)
        let column = MdStyle.markerWidth + MdStyle.markerGap
        if let marker = MdLayout.marker(b) {
            let width = ceil((marker as NSString).size(withAttributes: [.font: font(.body)]).width)
            let words = lead + max(MdStyle.markerWidth, width) + MdStyle.markerGap
            p.firstLineHeadIndent = lead
            p.headIndent = words
            p.tabStops = [NSTextTab(textAlignment: .natural, location: words)]
        } else if case .paragraph = b.kind, b.depth > 0 {
            // A list item's further paragraph: under the item's words.
            p.firstLineHeadIndent = lead + column
            p.headIndent = lead + column
        } else {
            p.firstLineHeadIndent = lead
            p.headIndent = lead
        }
        p.paragraphSpacing = last ? 0 : MdStyle.blockSpacing
        return p
    }

    /// A span: citations as small numbers in the accent's soft fill that
    /// open their source, links in the accent and underlined, the rest in
    /// the base's font made bold, italic or monospaced.
    private func span(_ s: MdSpan, base: MdStyle.Base) -> NSAttributedString {
        if s.cite > 0 {
            let parts = MdLayout.citation(s.cite)
            let out = NSMutableAttributedString(string: parts.gap, attributes: [.font: baseFont(base), .foregroundColor: UIColor.label])
            var chip: [NSAttributedString.Key: Any] = [
                .font: weighted(font(.caption1), .medium),
                .backgroundColor: UIColor(colours.accentSoft),
                .foregroundColor: UIColor(colours.accentSoftText),
            ]
            chip[.link] = URL(string: "\(MdStyle.citeScheme)://\(s.cite)")
            out.append(NSAttributedString(string: parts.chip, attributes: chip))
            return out
        }
        var f = baseFont(base)
        if s.bold, !base.bold { f = weighted(f, .semibold) }
        if s.code { f = UIFont.monospacedSystemFont(ofSize: f.pointSize, weight: weight(of: f)) }
        if s.italic, let d = f.fontDescriptor.withSymbolicTraits(f.fontDescriptor.symbolicTraits.union(.traitItalic)) {
            f = UIFont(descriptor: d, size: 0)
        }
        var a: [NSAttributedString.Key: Any] = [.font: f, .foregroundColor: UIColor.label]
        if s.code { a[.backgroundColor] = UIColor(colours.fill) }
        if s.strike { a[.strikethroughStyle] = NSUnderlineStyle.single.rawValue }
        if !s.link.isEmpty, let url = URL(string: s.link) {
            a[.link] = url
            a[.foregroundColor] = UIColor(colours.accent)
            a[.underlineStyle] = NSUnderlineStyle.single.rawValue
        }
        return NSAttributedString(string: MdLayout.text(s), attributes: a)
    }

    /// A text style's font at the person's text size.
    private func font(_ style: UIFont.TextStyle) -> UIFont {
        UIFont.preferredFont(forTextStyle: style, compatibleWith: UITraitCollection(preferredContentSizeCategory: UIContentSizeCategory(typeSize)))
    }

    /// The base's font as SwiftUI draws it: body, title 2 or 3 bold, or
    /// the headline.
    private func baseFont(_ base: MdStyle.Base) -> UIFont {
        switch base {
        case .body: font(.body)
        case .heading(let level): level == 1 ? weighted(font(.title2), .bold) : level == 2 ? weighted(font(.title3), .bold) : font(.headline)
        case .cell(let header): header ? weighted(font(.callout), .semibold) : font(.callout)
        }
    }

    /// `f` at another weight, keeping its text style's design and size.
    private func weighted(_ f: UIFont, _ w: UIFont.Weight) -> UIFont {
        UIFont(descriptor: f.fontDescriptor.addingAttributes([.traits: [UIFontDescriptor.TraitKey.weight: w]]), size: 0)
    }

    private func weight(of f: UIFont) -> UIFont.Weight {
        let traits = f.fontDescriptor.object(forKey: .traits) as? [UIFontDescriptor.TraitKey: Any]
        return (traits?[.weight] as? CGFloat).map { UIFont.Weight(rawValue: $0) } ?? .regular
    }
}

/// Styled text in a read-only, selectable text view sized to its text:
/// the width offered (or, with `hugs` or none offered, its longest
/// line's), and the height its lines take at that width.
struct SelectableText: UIViewRepresentable {
    let text: NSAttributedString
    var quotes: [NSRange] = []
    let colours: HearthColours
    /// What a tap on a link or citation does (none in a question).
    var actions: MdActions?
    /// Found by the UI tests.
    let identifier: String
    var hugs = false

    func makeCoordinator() -> Coordinator { Coordinator(actions: actions) }

    func makeUIView(context: Context) -> MdTextView {
        // The designated initialiser (TextKit 2, the default): the class
        // method init(usingTextLayoutManager:) makes the instance without
        // running a Swift subclass's property initialisers, and the first
        // use of `quotes` crashed.
        let v = MdTextView(frame: .zero)
        v.isEditable = false
        v.isSelectable = true
        v.isScrollEnabled = false
        v.backgroundColor = .clear
        v.textContainerInset = .zero
        v.textContainer.lineFragmentPadding = 0
        // Each link's own colours (a link's accent, a citation's soft
        // fill), not the text view's one link style.
        v.linkTextAttributes = [:]
        v.delegate = context.coordinator
        v.accessibilityIdentifier = identifier
        v.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        return v
    }

    func updateUIView(_ v: MdTextView, context: Context) {
        context.coordinator.actions = actions
        if v.attributedText?.isEqual(to: text) != true { v.attributedText = text }
        v.quotes = quotes
        v.barColour = UIColor(colours.border)
        // The selection and its handles in the account's accent.
        v.tintColor = UIColor(colours.accent)
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView v: MdTextView, context: Context) -> CGSize? {
        let offered = proposal.width.flatMap { $0.isFinite ? $0 : nil }
        var width: CGFloat
        if let offered, !hugs {
            width = offered
        } else {
            // The longest line, a point more so rounding never wraps it.
            let longest = text.boundingRect(with: CGSize(width: offered ?? .greatestFiniteMagnitude, height: .greatestFiniteMagnitude),
                                            options: [.usesLineFragmentOrigin, .usesFontLeading], context: nil).width
            width = ceil(longest) + 1
            if let offered { width = min(width, offered) }
        }
        let height = v.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude)).height
        return CGSize(width: width, height: ceil(height))
    }

    /// Opens links and citations with a tap, through the answer's actions.
    @MainActor
    final class Coordinator: NSObject, UITextViewDelegate {
        var actions: MdActions?

        init(actions: MdActions?) { self.actions = actions }

        func textView(_ textView: UITextView, primaryActionFor textItem: UITextItem, defaultAction: UIAction) -> UIAction? {
            guard case .link(let url) = textItem.content else { return defaultAction }
            return UIAction { [weak self] _ in self?.actions?.open(url) }
        }

        /// A web link keeps the system's menu (open, copy, share the
        /// link); the app's own addresses (a citation, a place in Hearth)
        /// have no page the system could open or preview, so none.
        func textView(_ textView: UITextView, menuConfigurationFor textItem: UITextItem,
                      defaultMenu: UIMenu) -> UITextItem.MenuConfiguration? {
            guard case .link(let url) = textItem.content, url.scheme == "https" || url.scheme == "http" else { return nil }
            return UITextItem.MenuConfiguration(menu: defaultMenu)
        }
    }
}

/// The text view, with a quote's bar beside each quoted paragraph (a
/// text view draws text only; the bars are views behind it, placed from
/// the paragraphs' lines each time the width or the text changes).
final class MdTextView: UITextView {
    var quotes: [NSRange] = [] {
        didSet { if quotes != oldValue { placedWidth = nil; setNeedsLayout() } }
    }
    var barColour: UIColor = .separator {
        didSet { bars.forEach { $0.backgroundColor = barColour } }
    }
    private var bars: [UIView] = []
    /// The width the bars were placed for.
    private var placedWidth: CGFloat?

    override var attributedText: NSAttributedString! {
        didSet { placedWidth = nil; setNeedsLayout() }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard placedWidth != bounds.width else { return }
        placedWidth = bounds.width
        placeBars()
    }

    private func placeBars() {
        while bars.count < quotes.count {
            let bar = UIView()
            bar.isUserInteractionEnabled = false
            bar.backgroundColor = barColour
            insertSubview(bar, at: 0)
            bars.append(bar)
        }
        while bars.count > quotes.count { bars.removeLast().removeFromSuperview() }
        for (bar, range) in zip(bars, quotes) {
            let lines = lineRects(range)
            guard let top = lines.map(\.minY).min(), let bottom = lines.map(\.maxY).max() else {
                bar.isHidden = true
                continue
            }
            bar.isHidden = false
            bar.frame = CGRect(x: 0, y: top, width: MdStyle.quoteBar, height: bottom - top)
        }
    }

    /// The rectangles of the lines `range` (UTF-16 offsets) lies on.
    private func lineRects(_ range: NSRange) -> [CGRect] {
        guard let start = position(from: beginningOfDocument, offset: range.location),
              let end = position(from: start, offset: range.length),
              let r = textRange(from: start, to: end) else { return [] }
        return selectionRects(for: r).map(\.rect).filter { $0.height > 0 && $0.minY.isFinite }
    }
}
#endif
