// A note's lines as attributed text and back. The editor's text view holds
// the title as its first paragraph and then one paragraph per line; each
// paragraph carries its line (a LineBox: kind, depth, tick, what the core
// carries), each run its marks (a bit set) and, when it has them, its
// link, chip and carried extras. What the person sees (fonts, indents,
// colours) is worked out from those here and never read back: reading a
// paragraph back only looks at the line and the marks, so a style can
// never leak into the page's document.

import HearthCore
import HearthKit
import SwiftUI
#if os(iOS)
import UIKit
typealias PlatformFont = UIFont
typealias PlatformColor = UIColor
typealias PlatformImage = UIImage
#else
import AppKit
typealias PlatformFont = NSFont
typealias PlatformColor = NSColor
typealias PlatformImage = NSImage
#endif

extension NSAttributedString.Key {
    /// A paragraph's line (LineBox), or TitleBox on the title.
    static let noteLine = NSAttributedString.Key("hearth.note.line")
    /// A run's marks (NoteMarks' raw value).
    static let noteMarks = NSAttributedString.Key("hearth.note.marks")
    /// A run's link, chip and extras (RunInfo), when it has any.
    static let noteRun = NSAttributedString.Key("hearth.note.run")
}

/// A run's marks as one bit set (the attribute the text view keeps).
struct NoteMarks: OptionSet, Hashable {
    let rawValue: Int
    static let bold = NoteMarks(rawValue: 1)
    static let italic = NoteMarks(rawValue: 2)
    static let underline = NoteMarks(rawValue: 4)
    static let strike = NoteMarks(rawValue: 8)
    static let code = NoteMarks(rawValue: 16)
    static let highlight = NoteMarks(rawValue: 32)

    init(rawValue: Int) { self.rawValue = rawValue }

    init(_ r: NoteRun) {
        var m: NoteMarks = []
        if r.bold { m.insert(.bold) }
        if r.italic { m.insert(.italic) }
        if r.underline { m.insert(.underline) }
        if r.strike { m.insert(.strike) }
        if r.code { m.insert(.code) }
        if r.highlight { m.insert(.highlight) }
        self = m
    }
}

/// A paragraph's line, kept on every character of the paragraph. A class,
/// so the layout can read it (and the list's marker, which changes when
/// lines above it do) without the text changing.
final class LineBox: NSObject {
    let line: NoteLine
    /// "•", "3.", or nil (NoteLines.markers).
    var marker: String?

    init(_ line: NoteLine, marker: String? = nil) {
        self.line = line
        self.marker = marker
    }
}

/// The title paragraph's mark.
final class TitleBox: NSObject {}

/// A run's link, chip source and carried extras, compared by value so
/// runs with the same ones read back as one.
final class RunInfo: NSObject {
    let link: String
    let chip: String
    let extra: String

    init(link: String, chip: String, extra: String) {
        self.link = link
        self.chip = chip
        self.extra = extra
    }

    override func isEqual(_ object: Any?) -> Bool {
        guard let o = object as? RunInfo else { return false }
        return o.link == link && o.chip == chip && o.extra == extra
    }

    override var hash: Int { link.hashValue ^ chip.hashValue ^ extra.hashValue }
}

/// The measures of the page (points; the type follows Dynamic Type).
enum NoteMetrics {
    /// The space after the title, and after the tags under it.
    static let belowTitle: CGFloat = 6
    /// The step of one list level.
    static let listStep: CGFloat = 28
    /// A checklist's circle.
    static let checkbox: CGFloat = 22
    /// A quote's indent and its bar's width.
    static let quoteStep: CGFloat = 18
    static let quoteBar: CGFloat = 3
    /// Code's inner margin.
    static let codeInset: CGFloat = 10
}

/// Writes lines as attributed text and reads paragraphs back as lines.
/// Not tied to the main actor: the layout fragments ask it for fonts
/// while drawing.
struct NoteText {
    /// The text's colours.
    let text: PlatformColor
    let muted: PlatformColor
    let accent: PlatformColor
    /// The height of the tags' bar, which stands in the space after the
    /// title (0: none).
    var tagsHeight: CGFloat = 0
    /// Draws the blocks (pictures, drawings, tables) the paragraphs hold.
    weak var host: NoteBlockHost?

    // MARK: Fonts

    /// The font of a line's text.
    static func font(_ line: NoteLine) -> PlatformFont {
        switch line.kind {
        case .heading:
            switch line.level {
            case 1: return styled(.title1, bold: true)
            case 2: return styled(.title2, bold: true)
            case 3: return styled(.title3, weight: .semibold)
            default: return styled(.headline)
            }
        case .code, .markdown:
            let body = styled(.body)
            return .monospacedSystemFont(ofSize: body.pointSize * 0.94, weight: .regular)
        default:
            return styled(.body)
        }
    }

    /// The title's font (Apple Notes' Title).
    static var titleFont: PlatformFont { styled(.title1, bold: true) }

    static func styled(_ style: PlatformFont.TextStyle, bold: Bool = false, weight: PlatformFont.Weight? = nil) -> PlatformFont {
        let base = PlatformFont.preferredFont(forTextStyle: style)
        if let weight { return .systemFont(ofSize: base.pointSize, weight: weight) }
        return bold ? .systemFont(ofSize: base.pointSize, weight: .bold) : base
    }

    /// `font` with the marks' bold, italic and code.
    static func font(_ font: PlatformFont, _ marks: NoteMarks) -> PlatformFont {
        if marks.contains(.code) { return .monospacedSystemFont(ofSize: font.pointSize * 0.94, weight: marks.contains(.bold) ? .bold : .regular) }
        var f = font
        if marks.contains(.bold) { f = with(f, bold: true) }
        if marks.contains(.italic) { f = with(f, italic: true) }
        return f
    }

    private static func with(_ font: PlatformFont, bold: Bool = false, italic: Bool = false) -> PlatformFont {
        #if os(iOS)
        var traits = font.fontDescriptor.symbolicTraits
        if bold { traits.insert(.traitBold) }
        if italic { traits.insert(.traitItalic) }
        guard let d = font.fontDescriptor.withSymbolicTraits(traits) else { return font }
        return UIFont(descriptor: d, size: font.pointSize)
        #else
        var traits = font.fontDescriptor.symbolicTraits
        if bold { traits.insert(.bold) }
        if italic { traits.insert(.italic) }
        return NSFont(descriptor: font.fontDescriptor.withSymbolicTraits(traits), size: font.pointSize) ?? font
        #endif
    }

    // MARK: Writing

    /// The whole page: the title, then a paragraph per line.
    func page(title: String, lines: [NoteLine], boxes: [LineBox]) -> NSAttributedString {
        let out = NSMutableAttributedString(attributedString: self.title(title, last: lines.isEmpty))
        for (i, line) in lines.enumerated() {
            out.append(paragraph(line, box: boxes[i], last: i == lines.count - 1))
        }
        return out
    }

    /// The title paragraph (with its line end unless it is the last).
    func title(_ words: String, last: Bool) -> NSAttributedString {
        let one = words.replacingOccurrences(of: "\n", with: " ")
        return NSAttributedString(string: last ? one : one + "\n", attributes: titleAttributes())
    }

    /// The title's attributes, for restyling what was typed into it. Kept
    /// apart from `title(_:last:)`: an empty title is an empty string,
    /// whose attributes cannot be read back (reading them crashed the
    /// app as a new note's first letter was typed).
    func titleAttributes() -> [NSAttributedString.Key: Any] {
        let p = NSMutableParagraphStyle()
        p.paragraphSpacing = NoteMetrics.belowTitle + (tagsHeight > 0 ? tagsHeight + NoteMetrics.belowTitle : 0)
        return [
            .font: Self.titleFont, .foregroundColor: text, .paragraphStyle: p, .noteLine: TitleBox(),
            .noteMarks: 0,
        ]
    }

    /// A line as a paragraph, with its line end unless it is the page's
    /// last.
    func paragraph(_ line: NoteLine, box: LineBox, last: Bool) -> NSAttributedString {
        let para = paragraphStyle(line)
        let base = Self.font(line)
        var common: [NSAttributedString.Key: Any] = [.paragraphStyle: para, .noteLine: box, .foregroundColor: text]
        let out = NSMutableAttributedString()
        if line.isBlock {
            common[.font] = base
            common[.noteMarks] = 0
            let a = NSMutableAttributedString(attributedString: NSAttributedString(attachment: NoteBlockAttachment(line: line, host: host)))
            a.addAttributes(common, range: NSRange(location: 0, length: a.length))
            out.append(a)
        } else {
            for run in line.runs {
                out.append(self.run(run, line: line, base: base, common: common))
            }
        }
        if !last {
            var end = common
            end[.font] = base
            end[.noteMarks] = 0
            out.append(NSAttributedString(string: "\n", attributes: end))
        }
        return out
    }

    /// The attributes typing at the start of an empty line takes.
    func typing(_ line: NoteLine, box: LineBox) -> [NSAttributedString.Key: Any] {
        [.paragraphStyle: paragraphStyle(line), .noteLine: box, .foregroundColor: text, .font: Self.font(line),
         .noteMarks: 0]
    }

    /// A run's text with its marks drawn.
    func run(_ r: NoteRun, line: NoteLine, base: PlatformFont, common: [NSAttributedString.Key: Any]) -> NSAttributedString {
        let marks = NoteMarks(r)
        var a = common
        a.merge(display(marks, base: base, link: r.link, done: Self.done(line))) { $1 }
        a[.noteMarks] = marks.rawValue
        if !r.link.isEmpty || !r.chip.isEmpty || !r.extra.isEmpty {
            a[.noteRun] = RunInfo(link: r.link, chip: r.chip, extra: r.extra)
        }
        if !r.chip.isEmpty {
            // A Markdown chip: its source shown as a small label.
            let chip = NSMutableAttributedString(attributedString: NSAttributedString(attachment: NoteChipAttachment(source: r.chip, font: base, colour: muted)))
            chip.addAttributes(a, range: NSRange(location: 0, length: chip.length))
            return chip
        }
        // Code keeps its line ends as line breaks inside the paragraph.
        let text = line.kind == .code || line.kind == .markdown ? r.text.replacingOccurrences(of: "\n", with: "\u{2028}") : r.text
        return NSAttributedString(string: text, attributes: a)
    }

    /// What marks look like: the font's weight and slant, lines under and
    /// through, a highlight, a link's colour.
    /// A ticked checklist item: its words go grey, as Apple Notes' do.
    static func done(_ line: NoteLine) -> Bool {
        line.kind == .task && line.checked && !line.cont
    }

    func display(_ marks: NoteMarks, base: PlatformFont, link: String, done: Bool = false) -> [NSAttributedString.Key: Any] {
        var a: [NSAttributedString.Key: Any] = [.font: Self.font(base, marks),
                                                .foregroundColor: done ? muted : link.isEmpty ? text : accent]
        if marks.contains(.underline) || !link.isEmpty { a[.underlineStyle] = NSUnderlineStyle.single.rawValue }
        if marks.contains(.strike) { a[.strikethroughStyle] = NSUnderlineStyle.single.rawValue }
        if marks.contains(.highlight) {
            a[.backgroundColor] = PlatformColor.systemYellow.withAlphaComponent(0.35)
        } else if marks.contains(.code) {
            a[.backgroundColor] = muted.withAlphaComponent(0.14)
        }
        return a
    }

    /// A line's indents and spacing: lists step by level (their marker
    /// drawn in the space), quotes step in for the bar, code stands in its
    /// box; headings have room above them.
    func paragraphStyle(_ line: NoteLine) -> NSParagraphStyle {
        let p = NSMutableParagraphStyle()
        var indent: CGFloat = CGFloat(line.quote) * NoteMetrics.quoteStep
        switch line.kind {
        case .bullet, .numbered:
            indent += CGFloat(line.depth) * NoteMetrics.listStep
        case .task:
            indent += CGFloat(max(1, line.depth) - 1) * NoteMetrics.listStep + NoteMetrics.checkbox + 10
        case .code, .markdown:
            indent += NoteMetrics.codeInset
            p.tailIndent = -NoteMetrics.codeInset
        case .heading:
            p.paragraphSpacingBefore = line.level <= 2 ? 10 : 6
        default:
            break
        }
        if line.cont { indent += CGFloat(max(1, line.depth)) * NoteMetrics.listStep }
        p.firstLineHeadIndent = indent
        p.headIndent = indent
        p.paragraphSpacing = line.kind == .task ? 8 : 4
        if line.kind == .task { p.minimumLineHeight = NoteMetrics.checkbox + 2 }
        return p
    }

    // MARK: Reading

    /// A paragraph read back as a line: its line's kind and what it
    /// carries, with the runs as typed. A block's paragraph is its line.
    static func line(of paragraph: NSAttributedString) -> NoteLine {
        let full = NSRange(location: 0, length: paragraph.length)
        let box = paragraph.length > 0 ? paragraph.attribute(.noteLine, at: 0, effectiveRange: nil) as? LineBox : nil
        var line = box?.line ?? .make(.paragraph)
        if line.isBlock { return line }
        var runs: [NoteRun] = []
        paragraph.enumerateAttributes(in: full) { attrs, range, _ in
            var s = (paragraph.string as NSString).substring(with: range)
            if line.kind == .code || line.kind == .markdown { s = s.replacingOccurrences(of: "\u{2028}", with: "\n") }
            let marks = NoteMarks(rawValue: attrs[.noteMarks] as? Int ?? 0)
            let info = attrs[.noteRun] as? RunInfo
            var run = NoteRun(text: s, bold: marks.contains(.bold), italic: marks.contains(.italic),
                              underline: marks.contains(.underline), strike: marks.contains(.strike),
                              code: marks.contains(.code), highlight: marks.contains(.highlight),
                              link: info?.link ?? "", chip: "", extra: info?.extra ?? "")
            if let info, !info.chip.isEmpty, s == "\u{FFFC}" { run.chip = info.chip }
            // Neighbours with the same marks are one run.
            if let last = runs.last, last.chip.isEmpty, run.chip.isEmpty, Self.sameMarks(last, run) {
                runs[runs.count - 1].text += run.text
            } else if !run.text.isEmpty {
                runs.append(run)
            }
        }
        line.runs = runs
        return line
    }

    static func sameMarks(_ a: NoteRun, _ b: NoteRun) -> Bool {
        NoteMarks(a) == NoteMarks(b) && a.link == b.link && a.extra == b.extra
    }
}

extension PlatformColor {
    /// One of Hearth's colours for light and dark, switched by the system
    /// as it draws (the text view's colours follow the appearance).
    static func themed(_ t: ThemedRGB) -> PlatformColor {
        #if os(iOS)
        UIColor { traits in
            let c = traits.userInterfaceStyle == .dark ? t.dark : t.light
            return UIColor(red: c.red, green: c.green, blue: c.blue, alpha: 1)
        }
        #else
        NSColor(name: nil) { appearance in
            let c = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? t.dark : t.light
            return NSColor(srgbRed: c.red, green: c.green, blue: c.blue, alpha: 1)
        }
        #endif
    }
}
