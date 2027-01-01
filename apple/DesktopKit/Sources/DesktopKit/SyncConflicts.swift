// Conflict copies (docs/plans/desktop.md, section 3, screen 4): Keep this
// copy gives the copy its original's name and puts the original in the
// system's Trash (the shared code's takePlace, only where the service says
// which file the original is); Keep both gives the copy a name of its own, so it is an
// ordinary file the service syncs. The shared code reads the copy's name
// and moves the files; the Trash is the app's.

import Foundation
import HearthDesktop

public struct SyncConflictFiles {
    /// Moves a file to the system's Trash (the Mac's FileManager.trashItem).
    private let trash: (URL) throws -> Void

    public init(trash: @escaping (URL) throws -> Void) {
        self.trash = trash
    }

    /// Keep this copy: the copy in the original's place, the original to
    /// the Trash. A failure leaves both files in the folder.
    public func keepCopy(_ conflict: ConflictCopy, in account: Account) throws {
        try trash(SyncPaths.url(takePlace(root: account.folder, copy: conflict), in: account))
    }

    /// Keep both: the copy gets a name of its own ("Report (laptop).docx",
    /// then "Report (laptop 2).docx"), the one every Hearth desktop app
    /// gives it, by the shared code, which replaces no file. Answers the
    /// new file.
    @discardableResult
    public func keepBoth(_ conflict: ConflictCopy, in account: Account) throws -> URL {
        try SyncPaths.url(HearthDesktop.keepBoth(root: account.folder, copy: conflict), in: account)
    }
}
