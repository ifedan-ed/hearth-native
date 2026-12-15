// The Library's shelf (docs/plans/native-everything.md, section 3): the
// books and PDFs one has opened in the reader, Continue reading on top,
// the shelves, and what each file's row says. Drawn from the core's store
// at once (offline too), then brought up to date from Hearth. The web's
// Library (web/src/screens/reader/Library.tsx) is the original: the same
// filters, the same search matching, the same wording.

import Foundation
import HearthCore
import Observation

/// The shelf as the Library screen shows it.
@MainActor
@Observable
public final class LibraryModel {
    /// The kinds the picker narrows to (the web's All, Books, PDFs).
    public enum Kind: String, CaseIterable, Hashable, Sendable {
        case all, books, pdfs

        public var title: String {
            switch self {
            case .all: "All"
            case .books: "Books"
            case .pdfs: "PDFs"
            }
        }

        /// Whether a file of `kind` is shown under this choice.
        func admits(_ kind: BookKind) -> Bool {
            switch self {
            case .all: true
            case .books: kind == .epub
            case .pdfs: kind == .pdf
            }
        }
    }

    /// Every file of the Library, in Hearth's order (latest opened first).
    public private(set) var books: [LibraryBook] = []
    /// The shelves, in Hearth's order.
    public private(set) var shelves: [LibraryShelf] = []
    /// Hearth's Library was read at least once on this device: an empty
    /// shelf then says "Nothing read yet", not a spinner.
    public private(set) var listed = false
    public private(set) var status: FolderModel.Status = .idle
    /// The files kept offline (themselves or by a kept folder).
    public private(set) var offline: Set<Int64> = []
    /// A short message about something that failed, shown once.
    public var notice: String?

    /// The picker's choice.
    public var kind: Kind = .all
    /// The shelf chip chosen; nil: every shelf.
    public var shelf: Int64?
    /// The search field's text.
    public var query = ""

    /// Continue reading as the core keeps it (read on last, unfinished,
    /// at most four).
    private var going: [LibraryBook] = []
    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let budgets: Budgets
    /// When the shelf was read from the store last: its first rows drawn
    /// end the shelf's budget (``rowsShown()``).
    @ObservationIgnored private var readAt: ContinuousClock.Instant?

    /// Made at sign-in; reads nothing until the shelf is first shown
    /// (``appeared()``), so the app's start does not pay for it.
    public init(core: any HearthProtocol, budgets: Budgets) {
        self.core = core
        self.budgets = budgets
    }

    /// The shelf's screen appeared: the store read the first time, then
    /// Hearth asked.
    public func appeared() async {
        if !loaded { reload() }
        await refresh()
    }

    /// The store was read at least once.
    @ObservationIgnored private var loaded = false

    /// The rows the list shows: the picker's kind, the chosen shelf and
    /// every word of the search (title, author, file name, shelf names).
    public var shown: [LibraryBook] {
        let names = Dictionary(shelves.map { ($0.id, $0.name) }, uniquingKeysWith: { a, _ in a })
        return books.filter { b in
            kind.admits(b.kind) && (shelf.map { b.shelves.contains($0) } ?? true)
                && Self.matches(b, query, shelfNames: b.shelves.compactMap { names[$0] })
        }
    }

    /// Continue reading's cards: only on the whole Library unsearched (the
    /// web steps them aside while narrowing).
    public var continueReading: [LibraryBook] {
        kind == .all && shelf == nil && query.trimmingCharacters(in: .whitespaces).isEmpty ? going : []
    }

    /// Nothing to show once the Library is known.
    public var isEmpty: Bool { listed && shown.isEmpty }

    /// The empty list's words, as the web's.
    public var emptyText: String {
        if shelf != nil { return "Nothing on this shelf" }
        if !query.trimmingCharacters(in: .whitespaces).isEmpty { return "No results" }
        switch kind {
        case .all: return "Nothing read yet"
        case .books: return "No books read yet"
        case .pdfs: return "No PDFs read yet"
        }
    }

    /// The shelves a file is on, by name, in the shelves' order.
    public func shelfNames(of book: LibraryBook) -> [String] {
        shelves.filter { book.shelves.contains($0.id) }.map(\.name)
    }

    /// A file's cover on the device (an EPUB's own, a PDF's first page),
    /// `px` wide: the core's thumbnail, cached after the first fetch.
    public func cover(_ book: LibraryBook, px: UInt32) async -> String? {
        try? await core.thumbnail(path: book.path, px: px)
    }

    /// Reads the shelf from the device's store.
    public func reload() {
        loaded = true
        readAt = ContinuousClock.now
        do {
            listed = try core.readerListed()
            books = try core.readerItems()
            going = try core.readerContinue()
            shelves = try core.readerShelves()
            offline = Set(try books.filter { try core.readerKeptOffline(fileId: $0.fileId) }.map(\.fileId))
            if let s = shelf, !shelves.contains(where: { $0.id == s }) { shelf = nil }
        } catch {
            status = .failed(CoreErrors.message(error))
        }
    }

    /// The list drew its first rows (or its empty state): the shelf's
    /// budget, from the store read to the screen, once per read.
    public func rowsShown() {
        guard let t = readAt else { return }
        readAt = nil
        budgets.libraryShown(books: books.count, in: ContinuousClock.now - t)
    }

    /// Brings the Library up to date from Hearth (places saved offline go
    /// first), then reads the store again.
    public func refresh() async {
        guard status != .refreshing else { return }
        status = .refreshing
        do {
            _ = try await core.readerRefresh()
            status = .idle
        } catch CoreError.Offline {
            status = .offline
        } catch {
            status = .failed(CoreErrors.message(error))
        }
        let measured = readAt
        reload()
        // A refresh is not the shelf's first rows: the budget stays the
        // first read's (or none, once it was reported).
        readAt = measured
    }

    /// Keeps a file offline (its bytes, an EPUB's text for read aloud) or
    /// lets it go.
    public func keepOffline(_ book: LibraryBook, _ on: Bool) async {
        await perform { try await self.core.readerKeepOffline(fileId: book.fileId, on: on) }
    }

    /// Takes a file out of the Library (its highlights stay on Hearth).
    public func remove(_ book: LibraryBook) async {
        await perform { try await self.core.readerForget(fileId: book.fileId) }
    }

    /// Puts a file on a shelf or takes it off.
    public func shelve(_ book: LibraryBook, on shelf: LibraryShelf, _ on: Bool) async {
        await perform { try await self.core.readerShelve(shelf: shelf.id, fileId: book.fileId, on: on) }
    }

    /// Makes a shelf; with `book`, puts it on the new shelf too (the web's
    /// shelving dialog makes and fills a shelf in one step).
    public func addShelf(_ name: String, putting book: LibraryBook? = nil) async {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        await perform {
            let s = try await self.core.readerShelfAdd(name: name)
            if let book { try await self.core.readerShelve(shelf: s.id, fileId: book.fileId, on: true) }
        }
    }

    public func renameShelf(_ shelf: LibraryShelf, to name: String) async {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty, name != shelf.name else { return }
        await perform { try await self.core.readerShelfRename(shelf: shelf.id, name: name) }
    }

    /// Removes a shelf; its files stay in the Library.
    public func deleteShelf(_ shelf: LibraryShelf) async {
        await perform { try await self.core.readerShelfDelete(shelf: shelf.id) }
    }

    /// Add books: a file chosen from Hearth, opened once so Hearth puts it
    /// in the Library (as opening it in the web's reader does).
    public func add(_ entry: FileEntry) async {
        guard Self.readable(entry) else { return }
        await perform { _ = try await self.core.readerOpen(fileId: entry.id) }
    }

    /// Whether the file is in the Library already (as last listed).
    public func holds(_ entry: FileEntry) -> Bool {
        books.contains { $0.fileId == entry.id }
    }

    /// What Add books offers: EPUB books and PDFs.
    public static func readable(_ entry: FileEntry) -> Bool {
        !entry.isDir && (entry.isBook || entry.isPdf)
    }

    /// The notice was shown.
    public func noticeSeen() {
        notice = nil
    }

    /// A change through the core, then the store read again; a failure is
    /// told once in the core's words.
    private func perform(_ change: @escaping @MainActor () async throws -> Void) async {
        do {
            try await change()
        } catch {
            notice = CoreErrors.message(error)
        }
        reload()
    }

    /// Whether every word of `query` is in the file's title, author, file
    /// name or shelves' names, accents and case aside (the web's matches).
    public static func matches(_ book: LibraryBook, _ query: String, shelfNames: [String]) -> Bool {
        let words = fold(query).split(whereSeparator: \.isWhitespace)
        guard !words.isEmpty else { return true }
        let hay = fold(([book.title, book.author, book.name] + shelfNames).joined(separator: " "))
        return words.allSatisfy { hay.contains($0) }
    }

    /// Lower case without accents.
    private static func fold(_ s: String) -> String {
        s.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil).lowercased()
    }
}

/// How a Library file's row and card read, as the web writes them.
public struct LibraryFormat: Sendable {
    public let locale: Locale
    public let calendar: Calendar

    public init(locale: Locale = .autoupdatingCurrent, calendar: Calendar = .autoupdatingCurrent) {
        self.locale = locale
        self.calendar = calendar
    }

    /// The row's second line: "Book · 42% · 2 days ago · 3 highlights".
    public func subline(_ book: LibraryBook, now: Date = Date()) -> String {
        var parts = [book.kind == .pdf ? "PDF" : "Book", percent(book.percent), ago(ms: book.openedAtMs, now: now)]
        if book.marks > 0 { parts.append("\(book.marks) \(book.marks == 1 ? "highlight" : "highlights")") }
        return parts.joined(separator: " · ")
    }

    /// How far through, whole percent.
    public func percent(_ p: Double) -> String {
        "\(Int(p.rounded()))%"
    }

    /// When, as the web's ago(): "Just now" under 45 seconds, relative
    /// words within a week, the date after that; "Never" for none.
    public func ago(ms: Int64, now: Date = Date()) -> String {
        guard ms > 0 else { return "Never" }
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        let seconds = abs(date.timeIntervalSince(now))
        if seconds < 45 { return "Just now" }
        if seconds < 86400 * 7 {
            // swift-foundation's style: the style's anchor is the date
            // described, the date formatted is the moment it is seen from.
            // The same words on Apple platforms and on Linux (where
            // Foundation has no RelativeDateTimeFormatter, so the Linux lane
            // could not build).
            return Date.AnchoredRelativeFormatStyle(anchor: date, presentation: .numeric, unitsStyle: .wide,
                                                    locale: locale, calendar: calendar).format(now)
        }
        return date.formatted(Date.FormatStyle(locale: locale, calendar: calendar, timeZone: calendar.timeZone)
            .day().month(.abbreviated).year())
    }
}

/// Where a Library file opens, decided in one place for the shelf and
/// Continue reading: an EPUB in the app's own reader, a PDF on the PDF
/// screen, and a kind this build has no reader of its own for (an
/// audiobook, since Hearth's Library plays them) in Hearth's web reader,
/// which opens every kind the Library holds.
public enum BookOpening: Equatable, Sendable {
    case reader
    case pdf
    case web(path: String)

    /// Where a file of `kind` opens.
    public static func of(_ kind: BookKind, fileId: Int64) -> BookOpening {
        switch kind {
        case .epub: .reader
        case .pdf: .pdf
        case .other: .web(path: "/reader/\(fileId)")
        }
    }
}

extension LibraryBook {
    /// Where this file opens.
    public var opening: BookOpening { .of(kind, fileId: fileId) }
}
