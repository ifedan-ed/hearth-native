// The composer's pieces below the views: the edit menu's Format marks
// (as Telegram's) and formatted pastes (Markdown, by the core's compose.rs, which Android's
// composer calls too), the voice note's slide to lock or to discard, and
// the device's speech recognition as Talk sees it.

import Foundation
import HearthCore

/// A mark of the edit menu's Format, in its order.
public enum DraftMark: String, Sendable, CaseIterable {
    case bold, italic, strikethrough, monospace, link, quote

    /// Its name in the menu.
    public var title: String {
        switch self {
        case .bold: "Bold"
        case .italic: "Italic"
        case .strikethrough: "Strikethrough"
        case .monospace: "Monospace"
        case .link: "Link"
        case .quote: "Quote"
        }
    }
}

/// The draft as the core edits it: the selection in UTF-16 units, as
/// the core and Android's field count.
public enum Drafts {
    /// `mark` put into `text` at `selection` (UTF-16 units), or taken off
    /// when it is there: the new text and selection.
    public static func apply(_ mark: DraftMark, to text: String, selection: Range<Int>) -> (text: String, selection: Range<Int>) {
        let m: TalkFormat = switch mark {
        case .bold: .bold
        case .italic: .italic
        case .strikethrough: .strike
        case .monospace: .code
        case .link: .link
        case .quote: .quote
        }
        let d = talkFormatDraft(text: text, start: UInt32(max(0, selection.lowerBound)), end: UInt32(max(0, selection.upperBound)),
                                mark: m)
        return (d.text, Int(d.start)..<Int(d.end))
    }

    /// What another app copied as Markdown, or nil when it holds no
    /// formatting (the text is pasted as it is).
    public static func pasted(text: String, html: String) -> String? {
        talkPastedMarkdown(text: text, html: html)
    }

    /// A range of String indices as UTF-16 units, and back.
    public static func units(_ range: Range<String.Index>, in text: String) -> Range<Int> {
        let a = text.utf16.distance(from: text.startIndex, to: range.lowerBound)
        let b = text.utf16.distance(from: text.startIndex, to: range.upperBound)
        return a..<b
    }

    public static func indices(_ range: Range<Int>, in text: String) -> Range<String.Index> {
        let n = text.utf16.count
        let a = text.utf16.index(text.startIndex, offsetBy: min(max(0, range.lowerBound), n))
        let b = text.utf16.index(text.startIndex, offsetBy: min(max(0, range.upperBound), n))
        return a..<b
    }
}

/// Where a held microphone's finger went: up far enough locks the
/// recording (it goes on with the finger lifted, under a bar of its own),
/// left far enough throws it away when let go; otherwise letting go sends.
public enum VoiceSlide: Sendable, Equatable {
    case holding, locked, discarding

    /// Points up for the lock, as Telegram's and WhatsApp's.
    public static let lockDistance: Double = 70
    /// Points left to throw it away (the existing slide).
    public static let discardDistance: Double = 80

    /// The slide for a finger moved by `dx`, `dy` points from where it
    /// pressed (up and left are negative). Up wins once past the mark:
    /// a finger moving up a little left of where it started still locks.
    public static func of(dx: Double, dy: Double) -> VoiceSlide {
        if -dy >= lockDistance { return .locked }
        if -dx >= discardDistance { return .discarding }
        return .holding
    }
}

/// The device's own speech recognition (the platform's, on the device
/// only): nothing of a voice note leaves the device for its words.
public protocol VoiceRecognizer: Sendable {
    /// The device recognises speech on the device itself (never offered
    /// otherwise).
    var available: Bool { get }
    /// The words of a voice note's file ("" when none were heard).
    func words(of file: URL) async throws -> String
}
