// A message's words as the bubble draws them: runs of plain text and
// links. The core finds the links (talk_text_parts: one set of rules for
// both apps and the web's), so nothing here reads an address.

import Foundation
import HearthCore

/// A link in a message.
public struct MessageLink: Sendable, Equatable, Identifiable {
    /// The address it opens (`https://` put before a `www.` address).
    public let address: String
    /// What "Copy link" copies: the address; a mailbox or number alone.
    public let copy: String
    /// The link as drawn: as written, a long one shortened in its middle.
    public let shown: String

    public var id: String { address }
    /// The address as a URL; nil when Foundation cannot read it (the
    /// words are then drawn plain).
    public var url: URL? { URL(string: address) }
}

/// A run of a message's words.
public struct TextPart: Sendable, Equatable {
    /// The words to draw.
    public let text: String
    /// The link they are; nil for plain words.
    public let link: MessageLink?
}

public enum MessageText {
    /// `text` as its runs.
    public static func parts(_ text: String) -> [TextPart] {
        talkTextParts(text: text).map { p in
            TextPart(text: p.text, link: p.address.map { MessageLink(address: $0, copy: p.copy, shown: p.text) })
        }
    }

    /// "1 member", "6 members": a group's size under its name.
    public static func members(_ count: UInt32) -> String {
        count == 1 ? "1 member" : "\(count) members"
    }
}

extension MessageBody {
    /// The words a person wrote, in which links are found: a text
    /// message's, or a photo's, video's or file's caption.
    public var words: String? {
        switch self {
        case .text(let t): t
        case .photo(_, let c), .video(_, let c), .file(_, let c): c.isEmpty ? nil : c
        default: nil
        }
    }
}
