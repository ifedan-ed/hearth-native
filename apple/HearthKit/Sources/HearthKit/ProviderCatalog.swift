// The system's file browser's view of the store (the File Provider
// extension's logic): items by Hearth's ids, folders in pages, and what
// changed since an anchor. The extension turns these into the system's
// types; everything here runs on Linux too, against the stand-in.

import Foundation
import HearthCore
#if canImport(Darwin)
import Darwin
#endif

/// Items and changes for the File Provider extension, read from the
/// core's store (the App Group's, shared with the app).
public struct ProviderCatalog: Sendable {
    /// The identifier the extension maps to the system's root container.
    public static let root = "/"

    /// Items read at a time (the system asks again for the next page).
    public static let pageSize: UInt64 = 200

    private let core: any HearthProtocol

    public init(core: any HearthProtocol) {
        self.core = core
    }

    /// An item's identifier: Hearth's id (stable across renames and moves).
    public static func identifier(_ e: FileEntry) -> String { String(e.id) }

    /// The identifier of the folder holding `e`.
    public func parentIdentifier(_ e: FileEntry) -> String {
        if e.parent == "/" || e.parent.isEmpty { return Self.root }
        return ((try? core.folderId(path: e.parent)) ?? nil).map { String($0) } ?? Self.root
    }

    /// The path of a container or item.
    public func path(of identifier: String) -> String? {
        if identifier == Self.root { return "/" }
        guard let id = Int64(identifier) else { return nil }
        if let e = try? core.fileEntryById(id: id) { return e.path }
        return (try? core.folderPath(id: id)) ?? nil
    }

    /// An item by identifier (nil: not on the device).
    public func item(_ identifier: String) -> FileEntry? {
        guard identifier != Self.root, let id = Int64(identifier) else { return nil }
        return (try? core.fileEntryById(id: id)) ?? nil
    }

    /// A page of a container's items, from `offset`; `next` is the next
    /// page's offset (nil: the last page).
    public func page(_ container: String, from offset: UInt64) throws -> (items: [FileEntry], next: UInt64?) {
        guard let path = path(of: container) else { throw CoreError.Internal(message: "no such folder") }
        let items = try core.folderPage(path: path, sort: .byName, offset: offset, limit: Self.pageSize)
        let next = items.count == Int(Self.pageSize) ? offset + Self.pageSize : nil
        return (items, next)
    }

    /// Lists a container on Hearth (a 304 when unchanged).
    public func refresh(_ container: String) async throws {
        guard let path = path(of: container) else { return }
        _ = try await core.refreshFolder(path: path)
        Self.returnFreedMemory()
    }

    /// Hands the pages a large listing left free back to the system: the
    /// allocator keeps them otherwise, and they count against the
    /// extension's memory limit (a folder of 10,000 entries).
    public static func returnFreedMemory() {
        #if canImport(Darwin)
        _ = malloc_zone_pressure_relief(nil, 0)
        #endif
    }

    /// The anchor now: the store's last change number.
    public func anchor() throws -> Int64 { try core.changeSeq() }

    /// What changed since `anchor`: items to update, identifiers gone, the
    /// new anchor and whether more wait.
    public func changes(since anchor: Int64) throws -> (updated: [FileEntry], gone: [String], anchor: Int64, more: Bool) {
        let c = try core.changesSince(seq: anchor, limit: Self.pageSize)
        return (c.updated, c.gone.map { String($0) }, c.seq, c.more)
    }

    /// An anchor as the system keeps it (eight bytes) and back.
    public static func data(_ anchor: Int64) -> Data { withUnsafeBytes(of: anchor.bigEndian) { Data($0) } }
    public static func anchor(_ data: Data) -> Int64? {
        guard data.count == 8 else { return nil }
        return data.reduce(Int64(0)) { ($0 << 8) | Int64($1) }
    }
}

/// Files the share sheet hands over, queued as uploads into `dir`: each
/// copied into the core's staging folder (the shared one) so the upload
/// owns its bytes after the sheet closes.
public func queueUploads(core: any HearthProtocol, files: [URL], into dir: String) throws -> [Int64] {
    let staging = URL(fileURLWithPath: try core.stagingDir())
    return try files.map { file in
        let folder = staging.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let staged = folder.appendingPathComponent(file.lastPathComponent)
        try FileManager.default.copyItem(at: file, to: staged)
        return try core.upload(local: staged.path, owned: true, dir: dir, name: file.lastPathComponent, replace: false)
    }
}
