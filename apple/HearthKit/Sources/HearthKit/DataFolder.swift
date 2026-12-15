// The app's data folder and the device's backups.

import Foundation

/// The folder the core keeps its store, the cached files and the unsent
/// work in.
public enum DataFolder {
    /// Makes `dir` when it is not there and keeps it out of the device's
    /// backups (iCloud's and a computer's). What is in it is a copy of
    /// what Hearth has, read back at the next sign-in; a backup would hold
    /// the person's notes, mail and files outside Hearth, and bring an old
    /// account's store back onto a restored or a new device, where the
    /// session (this device only, never in a backup) is not.
    ///
    /// Set each time the core is made: the mark is the folder's own, and
    /// goes with it when a wipe removes it.
    public static func keptOffBackups(_ dir: URL) throws {
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        #if canImport(Darwin)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var folder = dir
        try folder.setResourceValues(values)
        #endif
    }

    #if canImport(Darwin)
    /// Whether `dir` is kept out of the backups.
    public static func isOffBackups(_ dir: URL) -> Bool {
        (try? dir.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup) ?? false
    }
    #endif
}
