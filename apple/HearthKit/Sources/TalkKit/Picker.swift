// The composer's picker (the web's "GIFs and stickers"; the core's
// stickers.rs): its values, and the model of the sheet with its three
// tabs: Stickers (the packs' row, recent, search), GIFs (GIPHY, searched
// as the person types) and xkcd (Hearth's index by number or words).
// What is sent goes through Talk, sealed like any message in an
// Encrypted chat.

import Foundation
import HearthKit
import Observation

/// A sticker the picker offers: of a Telegram pack (sent by reference to
/// the server's picture) or an admin's pack (`sealed`: its picture sealed
/// into the chat).
public struct PickerSticker: Sendable, Equatable, Hashable, Identifiable {
    public let stickerId: Int64
    /// The pack it is from.
    public let set: Int64
    /// The emoji it is filed under, or an admin's pack's name for it.
    public let emoji: String
    public let width: UInt32
    public let height: UInt32
    /// The picture moves (an animated WebP).
    public let animated: Bool
    public let sealed: Bool
    public let mime: String

    public init(stickerId: Int64, set: Int64, emoji: String, width: UInt32 = 256, height: UInt32 = 256,
                animated: Bool = false, sealed: Bool = false, mime: String = "image/webp") {
        self.stickerId = stickerId
        self.set = set
        self.emoji = emoji
        self.width = width
        self.height = height
        self.animated = animated
        self.sealed = sealed
        self.mime = mime
    }

    /// One id across both kinds of pack (their ids count apart).
    public var id: String { "\(sealed ? "a" : "t")\(stickerId)" }
}

/// A pack in the picker.
public struct StickerPack: Sendable, Equatable, Identifiable {
    public enum State: Sendable, Equatable {
        case ready
        /// Hearth is still bringing it in.
        case fetching
        /// It failed, in Hearth's words.
        case failed(String)
    }

    public let id: Int64
    public let title: String
    public let state: State
    /// Stickers Telegram says it has (0 until known).
    public let total: Int64
    public let stickers: [PickerSticker]

    public init(id: Int64, title: String, state: State = .ready, total: Int64 = 0, stickers: [PickerSticker]) {
        self.id = id
        self.title = title
        self.state = state
        self.total = total
        self.stickers = stickers
    }
}

/// The Stickers tab's packs and recent stickers, and whether GIFs are on.
public struct StickerPicker: Sendable, Equatable {
    public let packs: [StickerPack]
    public let recent: [PickerSticker]
    public let gifs: Bool

    public init(packs: [StickerPack], recent: [PickerSticker], gifs: Bool) {
        self.packs = packs
        self.recent = recent
        self.gifs = gifs
    }
}

/// A GIPHY result: what a message carries, and the picker's preview.
public struct GifItem: Sendable, Equatable, Identifiable {
    public enum Kind: Sendable, Equatable { case gifs, stickers }

    /// `gif` or `sticker`.
    public let kind: String
    /// GIPHY's id.
    public let id: String
    public let title: String
    /// The picture sent (GIPHY's WebP).
    public let webp: String
    public let width: UInt32
    public let height: UInt32
    /// GIPHY's page of it.
    public let page: String
    /// The picker's small preview.
    public let preview: String

    public init(kind: String, id: String, title: String, webp: String, width: UInt32, height: UInt32, page: String,
                preview: String) {
        self.kind = kind
        self.id = id
        self.title = title
        self.webp = webp
        self.width = width
        self.height = height
        self.page = page
        self.preview = preview
    }
}

/// A comic of Hearth's xkcd index.
public struct Comic: Sendable, Equatable, Identifiable {
    public let num: Int64
    public let title: String
    public let alt: String
    public var id: Int64 { num }

    public init(num: Int64, title: String, alt: String) {
        self.num = num
        self.title = title
        self.alt = alt
    }
}

/// The picker's tabs, in their order.
public enum PickerTab: String, Sendable, CaseIterable {
    case stickers, gifs, xkcd
}

/// `/xkcd` and what follows it in the composer: the words to look for, or
/// nil when the draft is something else. Typed as the web's (a number or
/// words after one space).
public enum SlashXkcd {
    public static func query(_ draft: String) -> String? {
        let t = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard t.lowercased().hasPrefix("/xkcd") else { return nil }
        let rest = t.dropFirst(5)
        guard rest.isEmpty || rest.first?.isWhitespace == true else { return nil }
        return rest.trimmingCharacters(in: .whitespaces)
    }
}

/// The picker sheet over a chat's composer.
@MainActor
@Observable
public final class PickerModel: Identifiable {
    public let roomId: Int64
    public var tab: PickerTab {
        didSet { if tab != oldValue { search() } }
    }
    /// The search field (the tab's own words: stickers, GIPHY, comics).
    public var query = "" {
        didSet { if query != oldValue { search() } }
    }
    /// The packs and recent stickers once read (nil while reading).
    public private(set) var picker: StickerPicker?
    /// The pack the row has chosen to jump to.
    public var shownPack: Int64?
    /// The stickers the search found (empty query: nil, the packs show).
    public private(set) var found: [PickerSticker]?
    public private(set) var gifs: [GifItem]?
    public private(set) var comics: [Comic] = []
    /// GIPHY's GIFs or its stickers on the GIFs tab.
    public var gifKind: GifItem.Kind = .gifs {
        didSet { if gifKind != oldValue { search() } }
    }
    /// A send under way (the picker's tiles wait).
    public private(set) var busy = false
    public private(set) var error: String?

    @ObservationIgnored private let talk: any TalkService
    @ObservationIgnored private var searching: Task<Void, Never>?
    /// The pause after a keystroke before GIPHY or xkcd are asked (the web's 300 and 200 ms).
    @ObservationIgnored private let pause: Duration

    public init(talk: any TalkService, roomId: Int64, tab: PickerTab = .stickers, query: String = "",
                pause: Duration = .milliseconds(300)) {
        self.talk = talk
        self.roomId = roomId
        self.tab = tab
        self.query = query
        self.pause = pause
    }

    /// The tabs offered: GIFs only while the admins have them on.
    public var tabs: [PickerTab] {
        PickerTab.allCases.filter { $0 != .gifs || picker?.gifs == true }
    }

    /// The sheet opened: the packs read, the tab's first search made.
    public func load() async {
        do {
            picker = try await talk.stickerPicker()
            if tab == .gifs && picker?.gifs != true { tab = .stickers }
        } catch {
            self.error = CoreErrors.message(error)
        }
        search()
        await searching?.value
    }

    /// Runs the tab's search for the words, after a pause for GIPHY and
    /// xkcd (stickers are searched on the device at once).
    private func search() {
        searching?.cancel()
        let q = query.trimmingCharacters(in: .whitespaces)
        switch tab {
        case .stickers:
            found = q.isEmpty ? nil : talk.searchStickers(picker?.packs ?? [], query: q)
        case .gifs:
            guard picker?.gifs == true else { return }
            let kind = gifKind
            searching = Task { [weak self, talk, pause] in
                if !q.isEmpty { try? await Task.sleep(for: pause) }
                guard !Task.isCancelled else { return }
                do {
                    let got = try await talk.gifSearch(kind: kind, query: q)
                    if !Task.isCancelled { self?.gifs = got; self?.error = nil }
                } catch {
                    if !Task.isCancelled { self?.error = CoreErrors.message(error) }
                }
            }
        case .xkcd:
            guard !q.isEmpty else { comics = []; return }
            searching = Task { [weak self, talk, pause] in
                try? await Task.sleep(for: pause)
                guard !Task.isCancelled else { return }
                let got = (try? await talk.xkcd(query: q)) ?? []
                if !Task.isCancelled { self?.comics = got }
            }
        }
    }

    /// Waits for the search under way (tests).
    public func settled() async {
        await searching?.value
    }

    /// Sends a sticker; true when it went (the sheet closes).
    public func send(_ sticker: PickerSticker) async -> Bool {
        await sending { [talk, roomId] in _ = try await talk.sendSticker(roomId: roomId, sticker) }
    }

    public func send(_ gif: GifItem) async -> Bool {
        await sending { [talk, roomId] in _ = try talk.sendGif(roomId: roomId, gif) }
    }

    public func send(_ comic: Comic) async -> Bool {
        await sending { [talk, roomId] in _ = try await talk.sendXkcd(roomId: roomId, comic) }
    }

    private func sending(_ work: () async throws -> Void) async -> Bool {
        guard !busy else { return false }
        busy = true
        defer { busy = false }
        do {
            try await work()
            return true
        } catch {
            self.error = CoreErrors.message(error)
            return false
        }
    }
}
