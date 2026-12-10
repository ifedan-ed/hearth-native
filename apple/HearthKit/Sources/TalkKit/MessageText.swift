// A message's words as the bubble draws them: blocks of styled runs
// (paragraphs, headings, list items, quotes, code, rules, tables), each
// run plain words or a link. The core reads the Markdown and finds the
// links (talk_markdown: one set of rules for both apps, the web's own,
// Hearth's docs/talk-markdown.md), so nothing here reads a mark or an
// address.

import Foundation
import HearthCore

/// A link in a message.
public struct MessageLink: Sendable, Equatable, Identifiable {
    /// The address it opens (`https://` put before a `www.` address); a
    /// path of Hearth's own starts with `/`.
    public let address: String
    /// What "Copy link" copies: the address; a mailbox or number alone.
    public let copy: String
    /// The link as drawn: its words; a long bare address shortened in its
    /// middle.
    public let shown: String

    public var id: String { address }
    /// The address as a URL; nil when Foundation cannot read it (the
    /// words are then drawn plain).
    public var url: URL? { URL(string: address) }

    public init(address: String, copy: String, shown: String) {
        self.address = address
        self.copy = copy
        self.shown = shown
    }
}

/// A run of a message's words with one style.
public struct MessageSpan: Sendable, Equatable {
    /// The words to draw; a line break in them is a line break drawn.
    public let text: String
    public let bold: Bool
    public let italic: Bool
    /// Inline code: its characters as typed.
    public let code: Bool
    public let strike: Bool
    /// The link they are; nil for words.
    public let link: MessageLink?

    public init(text: String, bold: Bool = false, italic: Bool = false, code: Bool = false, strike: Bool = false,
                link: MessageLink? = nil) {
        self.text = text
        self.bold = bold
        self.italic = italic
        self.code = code
        self.strike = strike
        self.link = link
    }
}

/// How a table's column is aligned.
public enum MessageAlign: Sendable, Equatable {
    case start, left, center, right
}

/// What a block of a message is.
public enum MessageBlockKind: Sendable, Equatable {
    case paragraph
    /// A heading, level 1 to 6.
    case heading(Int)
    /// A list item's first block: its number in a numbered list, its box
    /// (ticked or not) when it is a task.
    case item(number: UInt64?, checked: Bool?)
    /// A code block: its text as typed, in one span.
    case code
    case rule
    /// A table: ``MessageBlock/rows``, the header first.
    case table
}

/// One block of a message's words.
public struct MessageBlock: Sendable, Equatable {
    public let kind: MessageBlockKind
    public let spans: [MessageSpan]
    /// How deep in lists it sits (0: not in a list).
    public let depth: Int
    /// How many quotes it is inside.
    public let quote: Int
    /// A table's rows: each row's cells, each cell's spans.
    public let rows: [[[MessageSpan]]]
    /// A table's columns' alignment.
    public let aligns: [MessageAlign]

    public init(kind: MessageBlockKind = .paragraph, spans: [MessageSpan] = [], depth: Int = 0, quote: Int = 0,
                rows: [[[MessageSpan]]] = [], aligns: [MessageAlign] = []) {
        self.kind = kind
        self.spans = spans
        self.depth = depth
        self.quote = quote
        self.rows = rows
        self.aligns = aligns
    }

    /// The block's text as typed (a code block's, for Copy code).
    public var text: String { spans.map(\.text).joined() }

    /// A paragraph standing by itself, outside any list or quote: the
    /// bubble sets the time at the end of its last line.
    public var isPlainParagraph: Bool { kind == .paragraph && depth == 0 && quote == 0 }
}

public enum MessageText {
    /// `text` as the blocks to draw.
    public static func blocks(_ text: String) -> [MessageBlock] {
        talkMarkdown(text: text).map { b in
            MessageBlock(kind: kind(b.kind), spans: b.spans.map(span), depth: Int(b.depth), quote: Int(b.quote),
                    rows: b.rows.map { $0.cells.map { $0.spans.map(span) } }, aligns: b.aligns.map(align))
        }
    }

    /// `text` without its Markdown marks, on one line: a quote's, a
    /// pinned message's or a preview's words.
    public static func plain(_ text: String) -> String {
        talkPlainText(text: text)
    }

    /// "1 member", "6 members": a group's size under its name.
    public static func members(_ count: UInt32) -> String {
        count == 1 ? "1 member" : "\(count) members"
    }

    private static func span(_ s: TalkMdSpan) -> MessageSpan {
        MessageSpan(text: s.text, bold: s.bold, italic: s.italic, code: s.code, strike: s.strike,
               link: s.address.map { MessageLink(address: $0, copy: s.copy, shown: s.text) })
    }

    private static func kind(_ k: TalkMdKind) -> MessageBlockKind {
        switch k {
        case .paragraph: .paragraph
        case .heading(let level): .heading(Int(level))
        case .item(let number, let checked): .item(number: number, checked: checked)
        case .code: .code
        case .rule: .rule
        case .table: .table
        }
    }

    private static func align(_ a: TalkMdAlign) -> MessageAlign {
        switch a {
        case .start: .start
        case .left: .left
        case .center: .center
        case .right: .right
        }
    }
}

extension MessageBody {
    /// The words a person wrote, in which marks and links are read: a
    /// text message's, or a photo's, video's or file's caption.
    public var words: String? {
        switch self {
        case .text(let t): t
        case .photo(_, let c), .video(_, let c), .file(_, let c): c.isEmpty ? nil : c
        default: nil
        }
    }
}
