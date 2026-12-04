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
        let copy = SyncPaths.url(conflict.copy, in: account)
        let original = SyncPaths.url(conflict.original, in: account)
        if files.fileExists(atPath: original.path) { try trash(original) }
        try files.moveItem(at: copy, to: original)
    }

    /// Keep both: the copy renamed to the first free "name n.ext" beside
    /// the original. Answers the new file.
    @discardableResult
    public func keepBoth(_ conflict: ConflictCopy, in account: Account) throws -> URL {
        let copy = SyncPaths.url(conflict.copy, in: account)
        let original = SyncPaths.url(conflict.original, in: account)
        let target = Self.freeName(for: original) { files.fileExists(atPath: $0.path) }
        try files.moveItem(at: copy, to: target)
        return target
    }

    /// "Report.docx" -> "Report 2.docx", "Report 3.docx"... the first that
    /// `taken` says is free (the Finder's rule for a duplicate's name).
    static func freeName(for original: URL, taken: (URL) -> Bool) -> URL {
        let folder = original.deletingLastPathComponent()
        let ext = original.pathExtension
        let stem = original.deletingPathExtension().lastPathComponent
        var n = 2
        while true {
            let name = ext.isEmpty ? "\(stem) \(n)" : "\(stem) \(n).\(ext)"
            let url = folder.appending(path: name)
            if !taken(url) { return url }
            n += 1
        }
    }
}
