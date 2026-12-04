// Where a Library file opens: the one place that decides, so the readers
// behind it can change without touching the shelf or Files.
//
// - EPUB books: the app's own reader (ReaderScreen, Readium) on iPhone and
//   iPad. Readium's Swift toolkit is UIKit-only, so on the Mac a book
//   opens in Hearth's web reader for now (a stated limit of build 16).
// - PDFs: the PDF seam (PdfOpener below), Hearth's PDF app today; the
//   native PDF reader (build 16's b16-pdf) replaces PdfOpener.open alone.

import HearthCore
import HearthKit
import SwiftUI

@MainActor
enum BookOpener {
    /// Opens a Library file.
    static func open(_ book: LibraryBook, app: AppModel) async {
        switch book.kind {
        case .epub: await openBook(fileId: book.fileId, title: book.title, app: app)
        case .pdf: await PdfOpener.open(fileId: book.fileId, title: book.title, app: app)
        // A kind of a newer Hearth's: this build has no reader for it.
        case .other: app.library?.notice = "Update Hearth"
        }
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

/// The PDF seam: a Library PDF opened. Today Hearth's PDF app (the same
/// page Files opens PDFs in); the native PDF reader replaces this body.
@MainActor
enum PdfOpener {
    static func open(fileId: Int64, title: String, app: AppModel) async {
        if let kept = KeptOffice.current, await kept.open("/pdf/\(fileId)", title: title) { return }
        await app.openWeb("/pdf/\(fileId)", title: title)
    }
}
