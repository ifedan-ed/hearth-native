// Conflict copies (docs/plans/desktop.md, section 3, screen 4): Keep this
// copy puts the original in the system's Trash and gives the copy its
// name; Keep both gives the copy a name of its own, the Finder's way
// ("Report 2.docx"), so it is an ordinary file the service syncs. The
// copy's name is read back by the shared code (conflictCopy); the files
// are the app's to move.

import Foundation
import HearthDesktop

public struct SyncConflictFiles {
    /// Moves a file to the system's Trash (the Mac's FileManager.trashItem).
    private let trash: (URL) throws -> Void
    private let files = FileManager.default

    public init(trash: @escaping (URL) throws -> Void) {
        self.trash = trash
    }

    /// Keep this copy: the original to the Trash, the copy in its place.
    public func keepCopy(_ conflict: ConflictCopy, in account: Account) throws {
        let copy = SyncPaths.url(conflict.path, in: account)
        let original = SyncPaths.url(conflict.original, in: account)
        if files.fileExists(atPath: original.path) { try trash(original) }
        try files.moveItem(at: copy, to: original)
    }

    /// Keep both: the copy renamed to the shared code's kept name
    /// ("Report (laptop).docx", then "Report (laptop 2).docx" while
    /// taken), the name every Hearth desktop app gives it. Answers the
    /// new file.
    @discardableResult
    public func keepBoth(_ conflict: ConflictCopy, in account: Account) throws -> URL {
        let copy = SyncPaths.url(conflict.path, in: account)
        let target = Self.freeName(for: conflict) { files.fileExists(atPath: SyncPaths.url($0, in: account).path) }
        let url = SyncPaths.url(target, in: account)
        try files.moveItem(at: copy, to: url)
        return url
    }

    /// The first kept name (numbered 1, 2, ...) that `taken` says is free.
    static func freeName(for conflict: ConflictCopy, taken: (String) -> Bool) -> String {
        var n: UInt32 = 1
        while taken(keptName(copy: conflict, number: n)) { n += 1 }
        return keptName(copy: conflict, number: n)
    }
}
