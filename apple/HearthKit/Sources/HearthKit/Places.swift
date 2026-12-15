// Files' places beside the folders: Recent, Favourites, Shared (with you,
// by you, links), Offline and the Trash (TrashModel). Each is a list the core keeps on the device
// and reads again from Hearth, shown in pages as a folder is.

import Foundation
import HearthCore
import Observation

/// A place of Files.
public enum Place: String, CaseIterable, Hashable, Sendable {
    case myFiles, recent, favourites, sharedWithMe, sharedByMe, links, offline, trash

    /// Its name, as the web's.
    public var title: String {
        switch self {
        case .myFiles: "My files"
        case .recent: "Recent"
        case .favourites: "Favourites"
        case .sharedWithMe: "Shared with you"
        case .sharedByMe: "Shared by you"
        case .links: "Links"
        case .offline: "Offline"
        case .trash: "Trash"
        }
    }

    /// Its icon in Hearth's set (design/icons.json, Fluent): the sidebar
    /// and the empty list draw the places in the same set as the rest.
    public var icon: String {
        switch self {
        case .myFiles: "ic_app_files"
        case .recent: "ic_clock"
        case .favourites: "ic_star_outline"
        case .sharedWithMe: "ic_people"
        case .sharedByMe: "ic_share"
        case .links: "ic_link"
        case .offline: "ic_make_offline"
        case .trash: "ic_delete"
        }
    }

    /// One of Shared's three lists (one chip and a segmented control on
    /// phones).
    public var isShared: Bool { self == .sharedWithMe || self == .sharedByMe || self == .links }

    /// The core's list behind it (My files is a folder; Offline is the
    /// pins; the trash is Hearth's, read by TrashModel).
    var list: FileList? {
        switch self {
        case .myFiles, .offline, .trash: nil
        case .recent: .recent
        case .favourites: .favourites
        case .sharedWithMe: .sharedWithMe
        case .sharedByMe: .sharedByMe
        case .links: .links
        }
    }
}

/// One row of a place: the entry, and for shares its second line.
public struct PlaceRow: Sendable, Equatable {
    public let entry: FileEntry
    /// Shares: who and the role ("Ada Lovelace · Can edit"); nil elsewhere.
    public let detail: String?
    /// Shares with one: the share's id, for Add to My files.
    public let shareId: Int64
    /// Something shared with one that is not in one's files yet.
    public var notPlaced: Bool { shareId != 0 && entry.path.isEmpty }
}

/// The role's words, as the web's sharing section writes them.
public func roleName(_ role: String) -> String {
    switch role {
    case "view": "Can view"
    case "edit": "Can edit"
    case "upload": "Upload only"
    case "custom": "Custom"
    default: role
    }
}

/// A place as the list shows it: rows from the device at once, then
/// Hearth's answer.
@MainActor
@Observable
public final class PlaceModel {
    public let place: Place
    public private(set) var count = 0
    /// Read at least once on this device.
    public private(set) var known = false
    public private(set) var status: FolderModel.Status = .idle
    private var generation = 0
    @ObservationIgnored private var rows: [Int: [PlaceRow]] = [:]
    @ObservationIgnored private let core: any HearthProtocol
    /// Offline's rows (a short list, read whole).
    @ObservationIgnored private var kept: [FileEntry] = []
    /// The order rows are read in (nil: Hearth's, as Home shows Recent).
    @ObservationIgnored private let sort: @MainActor () -> FileSort?
    /// Told after the place was read again from Hearth.
    @ObservationIgnored private let refreshed: @MainActor () -> Void

    init(core: any HearthProtocol, place: Place, refreshed: @escaping @MainActor () -> Void = {},
         sort: @escaping @MainActor () -> FileSort? = { .byName }) {
        self.core = core
        self.place = place
        self.refreshed = refreshed
        self.sort = sort
        reload()
    }

    public var isEmpty: Bool { known && count == 0 }

    /// The row at `index`, read with its page when first asked for.
    public func row(at index: Int) -> PlaceRow? {
        _ = generation
        if place == .offline {
            return index < kept.count ? PlaceRow(entry: kept[index], detail: nil, shareId: 0) : nil
        }
        guard let list = place.list else { return nil }
        let page = index / FolderModel.pageSize
        if rows[page] == nil {
            let read = try? core.listPage(list: list, sort: sort(), offset: UInt64(page * FolderModel.pageSize),
                                          limit: UInt64(FolderModel.pageSize))
            rows[page] = read?.map { r in
                let detail: String? = switch place {
                case .sharedWithMe, .sharedByMe: [r.owner, roleName(r.role)].filter { !$0.isEmpty }.joined(separator: " · ")
                case .links: [r.owner.isEmpty ? "Link" : r.owner, roleName(r.role)].joined(separator: " · ")
                default: nil
                }
                return PlaceRow(entry: r.entry, detail: detail, shareId: place == .sharedWithMe ? r.shareId : 0)
            }
        }
        guard let page = rows[page], index % FolderModel.pageSize < page.count else { return nil }
        return page[index % FolderModel.pageSize]
    }

    /// Reads the device's rows again.
    public func reload() {
        do {
            if place == .offline {
                kept = try core.keptItems(sort: sort() ?? .byName)
                count = kept.count
                known = true
            } else if let list = place.list {
                count = Int(try core.listCount(list: list))
                known = try core.listKnown(list: list)
            }
        } catch {
            status = .failed(CoreErrors.message(error))
        }
        rows = [:]
        generation += 1
    }

    /// Reads the place from Hearth (Offline: lists the kept folders again
    /// and fetches what changed).
    public func refresh() async {
        guard status != .refreshing else { return }
        status = .refreshing
        do {
            if place == .offline {
                _ = try await core.catchUp(budgetMs: 0)
            } else if let list = place.list {
                _ = try await core.refreshList(list: list)
            }
            status = .idle
            refreshed()
        } catch CoreError.Offline {
            status = .offline
        } catch {
            status = .failed(CoreErrors.message(error))
        }
        reload()
    }
}
