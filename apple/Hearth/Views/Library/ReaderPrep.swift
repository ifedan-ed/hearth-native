// A book readied before it is asked for, so opening it costs only the
// page: the EPUB parsed once by Readium and kept for the book's next open
// (re-parsed only when the bytes on the device change), and WebKit's
// processes started before the first page needs them. The shelf readies
// the book one is most likely to open next (the first of Continue
// reading); the reader starts the parse while it reads the place's words,
// so the two do not wait for each other.

#if os(iOS)
import HearthCore
import HearthKit
@preconcurrency import ReadiumShared
import WebKit

@MainActor
enum ReaderPrep {
    /// The publication last parsed, and which bytes it came from.
    private struct Kept {
        let fileId: Int64
        let local: String
        let etag: String
        let publication: Publication
    }

    private static var kept: Kept?
    /// The parse under way (the shelf's or an open's), awaited rather than
    /// started twice.
    private static var parsing: (fileId: Int64, task: Task<Void, Never>)?
    /// An empty web view whose load started WebKit's processes (web
    /// content, networking, GPU); held so they stay up for the reader.
    private static var warm: WKWebView?

    /// Starts WebKit's processes, once.
    static func warmWebKit() {
        guard warm == nil else { return }
        let view = WKWebView(frame: .zero)
        view.loadHTMLString("", baseURL: nil)
        warm = view
    }

    /// The shelf is up: the first of Continue reading, when it was read on
    /// this device before (its bytes are here, so nothing is fetched for a
    /// book that may not be opened), parsed ahead.
    static func prepare(_ book: LibraryBook?, core: any HearthProtocol) {
        guard let book, book.kind == .epub else { return }
        warmWebKit()
        guard (try? core.readerBookKept(fileId: book.fileId)) != nil else { return }
        start(fileId: book.fileId, path: book.path, core: core)
    }

    /// Begins parsing a book's EPUB in the background, unless that is
    /// already under way.
    static func start(fileId: Int64, path: String, core: any HearthProtocol) {
        if parsing?.fileId == fileId { return }
        let task = Task {
            await ready(fileId: fileId, path: path, core: core)
            if parsing?.fileId == fileId { parsing = nil }
        }
        parsing = (fileId, task)
    }

    /// The book's publication: the parse under way awaited, then the kept
    /// one when the device's bytes are the same, else parsed now.
    static func publication(fileId: Int64, path: String, core: any HearthProtocol) async -> Result<Publication, Error> {
        if let p = parsing, p.fileId == fileId { await p.task.value }
        return await ready(fileId: fileId, path: path, core: core)
    }

    /// The bytes on the device (fetched when not there; a quick check when
    /// they are), then the kept publication when it came from them.
    @discardableResult
    private static func ready(fileId: Int64, path: String, core: any HearthProtocol) async -> Result<Publication, Error> {
        do {
            let file = try await core.openFile(path: path)
            if let k = kept, k.fileId == fileId, k.local == file.local, k.etag == file.etag {
                return .success(k.publication)
            }
            switch await EPUBFile.open(file.local) {
            case .success(let p):
                kept = Kept(fileId: fileId, local: file.local, etag: file.etag, publication: p)
                return .success(p)
            case .failure(let e):
                return .failure(e)
            }
        } catch {
            return .failure(error)
        }
    }
}
#endif
