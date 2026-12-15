// The data folder stays out of the device's backups.

import Foundation
import Testing
@testable import HearthKit

struct DataFolderTests {
    @Test func theFolderIsMade() throws {
        let dir = FileManager.default.temporaryDirectory.appending(path: "hearth-data-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer { try? FileManager.default.removeItem(at: dir) }
        try DataFolder.keptOffBackups(dir)
        var isDir: ObjCBool = false
        #expect(FileManager.default.fileExists(atPath: dir.path, isDirectory: &isDir) && isDir.boolValue)
        // Again, over a folder already there: no error.
        try DataFolder.keptOffBackups(dir)
    }

    #if canImport(Darwin)
    /// A folder made by anything else is in the backups; the app's is not,
    /// and is not again after a wipe removed it and the core was made anew.
    @Test func theFolderIsOffTheBackups() throws {
        let dir = FileManager.default.temporaryDirectory.appending(path: "hearth-data-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer { try? FileManager.default.removeItem(at: dir) }
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        #expect(!DataFolder.isOffBackups(dir))
        try DataFolder.keptOffBackups(dir)
        #expect(DataFolder.isOffBackups(dir))

        try FileManager.default.removeItem(at: dir)
        try DataFolder.keptOffBackups(dir)
        #expect(DataFolder.isOffBackups(dir))
    }
    #endif
}
