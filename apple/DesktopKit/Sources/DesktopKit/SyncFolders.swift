// Selective sync (Settings, Sync, Folders): the service's folder lines
// (`folders`) as an outline of checks, and each check sent back as
// `folders exclude|include`. A folder left out takes its subfolders with it,
// so their checks show unchecked and cannot be changed until it is synced
// again.

import Foundation
import HearthDesktop
import Observation

/// One folder in the outline.
public struct SyncFolder: Identifiable, Equatable, Sendable {
    /// From the synced folder.
    public let path: String
    /// The service's state: nil for a word this app does not know (then
    /// `word` is shown), or for a parent the service did not list.
    public let choice: FolderChoice?
    /// The service's word for the state.
    public let word: String
    /// Left out because a folder above it is.
    public let outByParent: Bool
    /// Its subfolders; nil when it has none (the outline's leaf).
    public let children: [SyncFolder]?

    public var id: String { path }
    public var name: String { SyncPaths.name(path) }
    /// The check: synced, or waiting to be (only "not synced" and
    /// "waiting", chosen as left out, are unchecked).
    public var checked: Bool { !outByParent && choice != .notSynced && choice != .waiting }
    /// Whether the person can change it.
    public var changeable: Bool { !outByParent && choice != nil }
}

public enum SyncFolderTree {
    /// The outline of `lines` (paths in any order; a parent the service
    /// did not list is made, with no state of its own).
    public static func build(_ lines: [FolderLine]) -> [SyncFolder] {
        var byPath: [String: FolderLine] = [:]
        for line in lines { byPath[line.path] = line }
        // Every listed path and every parent of one.
        var all = Set<String>()
        for path in byPath.keys {
            var parts = path.split(separator: "/").map(String.init)
            while !parts.isEmpty {
                all.insert(parts.joined(separator: "/"))
                parts.removeLast()
            }
        }
        // Grouped by parent once, so a large tree is built in one pass.
        let byParent = Dictionary(grouping: all, by: { parentPath($0) ?? "" })
        func children(of parent: String?, outByParent: Bool) -> [SyncFolder] {
            (byParent[parent ?? ""] ?? [])
                .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
                .map { path in
                    let line = byPath[path]
                    let choice = line.flatMap { folderChoice(line: $0) }
                    let out = outByParent || choice == .notSynced || choice == .waiting
                    let below = children(of: path, outByParent: out)
                    return SyncFolder(path: path, choice: choice, word: line?.state ?? "", outByParent: outByParent,
                                      children: below.isEmpty ? nil : below)
                }
        }
        return children(of: nil, outByParent: false)
    }

    private static func parentPath(_ path: String) -> String? {
        guard let slash = path.lastIndex(of: "/") else { return nil }
        return String(path[..<slash])
    }
}

@MainActor
@Observable
public final class SyncFoldersModel {
    public private(set) var folders: [SyncFolder] = []
    public private(set) var loaded = false
    public private(set) var failure: String?

    @ObservationIgnored private let desktop: any DesktopProtocol
    @ObservationIgnored public let account: String

    /// The folders of account `account` (its id).
    public init(desktop: any DesktopProtocol, account: String) {
        self.desktop = desktop
        self.account = account
    }

    /// Asks the service for the folders.
    public func load() async {
        let (desktop, id) = (desktop, account)
        do {
            let lines = try await Blocking.run { try desktop.folders(id: id) }
            folders = SyncFolderTree.build(lines)
            failure = nil
        } catch {
            failure = SyncWords.of(error)
        }
        loaded = true
    }

    /// Checks or unchecks `path`, then reads the folders again.
    public func set(_ path: String, synced: Bool) async {
        let (desktop, id) = (desktop, account)
        do {
            _ = try await Blocking.run {
                synced ? try desktop.include(id: id, path: path) : try desktop.exclude(id: id, path: path)
            }
        } catch {
            failure = SyncWords.of(error)
            return
        }
        await load()
    }
}
