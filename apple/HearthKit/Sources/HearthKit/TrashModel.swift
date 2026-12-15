// Hearth's trash as the Trash place shows it: what was deleted, newest
// first; each put back where it was or deleted for good; the whole trash
// emptied. The trash is Hearth's alone: nothing of it is kept on the
// device, so the list is what the last reading answered, and with no
// network a change says so.

import Foundation
import HearthCore
import Observation

@MainActor
@Observable
public final class TrashModel {
    /// What is in the trash, newest first; empty until the first reading.
    public private(set) var items: [TrashEntry] = []
    /// Read at least once since the app started.
    public private(set) var known = false
    public private(set) var status: FolderModel.Status = .idle
    @ObservationIgnored private let core: any HearthProtocol

    init(core: any HearthProtocol) {
        self.core = core
    }

    public var isEmpty: Bool { known && items.isEmpty }

    /// Reads the trash from Hearth.
    public func refresh() async {
        guard status != .refreshing else { return }
        status = .refreshing
        do {
            items = try await core.trashItems()
            known = true
            status = .idle
        } catch CoreError.Offline {
            status = .offline
        } catch {
            status = .failed(CoreErrors.message(error))
        }
    }

    /// Puts `item` back where it was (the core tells the folder it is in,
    /// which shows it).
    public func restore(_ item: TrashEntry) async {
        await change { _ = try await self.core.trashRestore(id: item.id) }
    }

    /// Deletes `item` for good.
    public func deleteForever(_ item: TrashEntry) async {
        await change { try await self.core.trashDelete(id: item.id) }
    }

    /// Deletes everything in the trash for good.
    public func empty() async {
        await change { try await self.core.trashEmpty() }
    }

    /// One change, then the trash read again (Hearth's list is the truth).
    private func change(_ work: @MainActor () async throws -> Void) async {
        do {
            try await work()
        } catch CoreError.Offline {
            status = .offline
            return
        } catch {
            status = .failed(CoreErrors.message(error))
            return
        }
        await refresh()
    }

    /// The folder `item` was in, as the row says it: its name, or
    /// "My files" for the top.
    public static func folderName(of item: TrashEntry) -> String {
        let parts = item.originalPath.split(separator: "/")
        return parts.count > 1 ? String(parts[parts.count - 2]) : "My files"
    }
}
