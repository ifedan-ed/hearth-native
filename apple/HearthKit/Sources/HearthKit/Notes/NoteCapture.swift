// Quick capture's draft: what is gathered before Save (words, links,
// pictures, a voice note with its words), and the links found in shared
// text. The core turns it into a page in the inbox (notes_capture).

import Foundation
import Observation

/// What Quick capture or the share sheet has gathered.
public struct NoteCapture: Equatable, Sendable {
    /// Typed or shared words; a line that is only an address is a link.
    public var text: String
    /// Shared addresses (the share sheet's URLs).
    public var links: [String]
    /// Pictures on the device; the core takes them over.
    public var pictures: [URL]
    /// A recording on the device, taken over likewise.
    public var voice: URL?
    /// The system's on-device transcription of the recording.
    public var transcript: String

    public init(text: String = "", links: [String] = [], pictures: [URL] = [], voice: URL? = nil, transcript: String = "") {
        self.text = text
        self.links = links
        self.pictures = pictures
        self.voice = voice
        self.transcript = transcript
    }

    /// Nothing to save.
    public var isEmpty: Bool {
        text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && links.isEmpty && pictures.isEmpty && voice == nil
    }

    /// Shared words split into words and links: each piece that is only a
    /// web address is a link, the rest stays as typed (the share sheet's
    /// subject and text, a page's title and its address).
    public static func shared(_ pieces: [String]) -> NoteCapture {
        var words: [String] = []
        var links: [String] = []
        for p in pieces.map({ $0.trimmingCharacters(in: .whitespacesAndNewlines) }) where !p.isEmpty {
            if isAddress(p) {
                if !links.contains(p) { links.append(p) }
            } else if !words.contains(p) {
                words.append(p)
            }
        }
        return NoteCapture(text: words.joined(separator: "\n"), links: links)
    }

    /// Whether `s` is a web address alone.
    public static func isAddress(_ s: String) -> Bool {
        (s.hasPrefix("https://") || s.hasPrefix("http://")) && !s.contains(where: \.isWhitespace)
    }
}

/// Quick capture's draft as its sheet shows it, held outside the view: the
/// share sheet's Note keeps its words and pictures while Files shows.
@MainActor
@Observable
public final class CaptureDraft {
    public var note: NoteCapture
    /// How many items shared, picked or taken could not be read.
    public private(set) var unread: Int

    public init(_ note: NoteCapture = NoteCapture(), unread: Int = 0) {
        self.note = note
        self.unread = unread
    }

    /// A picture picked or taken; nil: one that could not be read.
    public func add(_ picture: URL?) {
        if let picture { note.pictures.append(picture) } else { unread += 1 }
    }

    /// Drops the pictures whose file is gone (taken over in Files).
    public func dropMissing() {
        note.pictures.removeAll { !FileManager.default.fileExists(atPath: $0.path) }
    }
}
