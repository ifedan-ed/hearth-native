// Where a Library file opens: the one place that decides, so the readers
// behind it can change without touching the shelf or Files.
//
// - EPUB books: the app's own reader (ReaderScreen, Readium) on iPhone and
//   iPad. Readium's Swift toolkit is UIKit-only, so on the Mac a book
//   opens in Hearth's web reader for now (a stated limit of build 16).
// - PDFs: the PDF seam (PdfOpener below): the PDF screen, as Files opens
//   them.
// - Any other kind (audiobooks, since Hearth's Library plays them): Hearth's
//   web reader in the app's web view.

import HearthCore
import HearthKit
import SwiftUI

@MainActor
enum BookOpener {
    /// Opens a Library file.
    static func open(_ book: LibraryBook, app: AppModel) async {
        switch book.opening {
        case .reader: await openBook(fileId: book.fileId, title: book.title, app: app)
        case .pdf: await PdfOpener.open(fileId: book.fileId, title: book.title, folder: parent(of: book.path), app: app)
        case .web(let path): await app.openWeb(path, title: book.title)
        }
    }

    /// Opens a link to a Library file (/reader/<id>): its kind from the
    /// shelf, else from Hearth's reader, so a file with no reader here (an
    /// audiobook) opens Hearth's web reader rather than the EPUB reader.
    static func openLink(fileId: Int64, app: AppModel) async {
        let kind: BookKind
        if let known = app.library?.books.first(where: { $0.fileId == fileId }) {
            kind = known.kind
        } else if let opened = try? await app.core.readerOpen(fileId: fileId) {
            kind = opened.kind
        } else {
            // Not readable from here now: the reader says why.
            kind = .epub
        }
        switch BookOpening.of(kind, fileId: fileId) {
        case .reader: await openBook(fileId: fileId, title: "", app: app)
        case .pdf: await PdfOpener.open(fileId: fileId, title: "", app: app)
        case .web(let path): await app.openWeb(path)
        }
    }

    /// The folder a path is in ("/" for a file at the top).
    private static func parent(of path: String) -> String {
        let up = (path as NSString).deletingLastPathComponent
        return up.isEmpty ? "/" : up
    }

    /// Opens an EPUB book (from the Library or Files).
    static func openBook(fileId: Int64, title: String, app: AppModel) async {
        #if os(iOS)
        app.read(fileId: fileId, title: title)
        #else
        await app.openWeb("/reader/\(fileId)", title: title)
        #endif
    }
}

/// The PDF seam: a Library PDF opened on the PDF screen, as Files opens
/// PDFs. A file the device has never listed has no row to open there yet:
/// Hearth's PDF app shows it, as a /pdf/<id> link does (AppModel.openScreen).
@MainActor
enum PdfOpener {
    /// `folder`: the file's folder, read from Hearth when the device has
    /// never listed it, so the PDF still opens here (a book opened from
    /// the Library is often in a folder never opened in Files).
    static func open(fileId: Int64, title: String, folder: String? = nil, app: AppModel) async {
        var known = (try? app.core.fileEntryById(id: fileId)) ?? nil
        if known == nil, let folder {
            _ = try? await app.core.refreshFolder(path: folder)
            known = (try? app.core.fileEntryById(id: fileId)) ?? nil
        }
        if let entry = known {
            // To read, as the web's Library opens it: the editing tools
            // behind Edit, at Hearth's reading place.
            app.openPdf(entry, reading: true)
            return
        }
        if let kept = KeptOffice.current, await kept.open("/pdf/\(fileId)", title: title) { return }
        await app.openWeb("/pdf/\(fileId)", title: title)
    }
}
