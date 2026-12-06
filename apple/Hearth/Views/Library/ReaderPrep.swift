// A book readied before it is asked for, so opening it costs only the
// page: the EPUB parsed once by Readium and kept for the book's next open
// (re-parsed only when the bytes on the device change), and the web views
// its first pages load in made, their processes running, before the open
// asks for them. The shelf readies the book one is most likely to open
// next (the first of Continue reading); the reader starts the parse while
// it reads the place's words, so the two do not wait for each other.

#if os(iOS)
import HearthCore
import HearthKit
@preconcurrency import ReadiumNavigator
@preconcurrency import ReadiumShared
import UIKit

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
    /// Makes Readium's web views for the next open's pages (the page
    /// shown and the chapter Readium loads ahead, `EPUBPage.preloadNext`),
    /// each loading a small page so its web content process is running when
    /// the book's page loads in it: starting that process was most of an
    /// open (about 420 ms of 670 on the iPhone simulator, budgets run
    /// 19a0b52b). Views not yet used count, so calling it again makes only
    /// what an open took. They wait in the key window, the one on screen;
    /// with none (the app not in front) there is no open to ready.
    static func prepareWebViews() {
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        guard let window = windows.first(where: \.isKeyWindow) else { return }
        EPUBNavigatorViewController.prepareWebViews(count: 1 + EPUBPage.preloadNext, in: window)
    }

    /// The shelf is up: the first of Continue reading, when it was read on
    /// this device before (its bytes are here, so nothing is fetched for a
    /// book that may not be opened), parsed ahead.
    static func prepare(_ book: LibraryBook?, core: any HearthProtocol) {
        guard let book, book.kind == .epub else { return }
        prepareWebViews()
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
