// The Files list: a folder's rows from the device's cache first, then
// from Hearth.

import Foundation
import HearthCore
import Observation

/// One folder as the list shows it. The rows are read from the core's
/// cache in pages, on demand, as rows come on screen, so a folder of
/// 10,000 entries never crosses the boundary whole and its first rows are
/// drawn before Hearth answers.
@MainActor
@Observable
public final class FolderModel {
    /// Rows read from the cache at a time.
    public static let pageSize = 100

    /// Where a refresh with Hearth stands.
    public enum Status: Equatable, Sendable {
        case idle
        case refreshing
        /// Hearth was not reachable: the cache is what is shown.
        case offline
        /// Hearth refused, in its words.
        case failed(String)
    }

    public let path: String
    /// Entries in the cache.
    public private(set) var count = 0
    /// Listed at least once on this device (else an empty count means
    /// "not known yet", not "empty").
    public private(set) var listed = false
    public private(set) var status: Status = .idle
    /// Bumped when the cached rows are read again; rows read it, so a
    /// change redraws them.
    private var generation = 0

    @ObservationIgnored private var pages: [Int: [FileEntry]] = [:]
    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let budgets: Budgets
    /// When the model was made, until its first row is drawn from the cache.
    @ObservationIgnored private var openedAt: ContinuousClock.Instant?
    /// From the model being made to its view on screen.
    @ObservationIgnored private var viewAfter: Duration?

    init(core: any HearthProtocol, path: String, budgets: Budgets) {
        self.core = core
        self.path = path
        self.budgets = budgets
        let opened = ContinuousClock.now
        reload()
        openedAt = count > 0 ? opened : nil
    }

    /// The folder's name, or nil for the top of the tree.
    public var name: String? {
        path == "/" ? nil : path.split(separator: "/").last.map(String.init)
    }

    /// Listed, and nothing in it.
    public var isEmpty: Bool { listed && count == 0 }

    /// The row at `index`, read from the cache with its page when first
    /// asked for. Nil only when the cache cannot be read.
    public func entry(at index: Int) -> FileEntry? {
        _ = generation
        let page = index / Self.pageSize
        if pages[page] == nil {
            let offset = UInt64(page * Self.pageSize)
            pages[page] = try? core.folderPage(path: path, offset: offset, limit: UInt64(Self.pageSize))
        }
        guard let rows = pages[page], index % Self.pageSize < rows.count else { return nil }
        return rows[index % Self.pageSize]
    }

    /// The folder's view came on screen (the open's first part).
    public func viewAppeared() {
        guard let opened = openedAt, viewAfter == nil else { return }
        viewAfter = ContinuousClock.now - opened
    }

    /// A row came on screen; the first one ends the open's measurement.
    public func rowAppeared(at index: Int) {
        guard index == 0, let opened = openedAt else { return }
        openedAt = nil
        budgets.firstRowsShown(entries: count, sinceOpen: ContinuousClock.now - opened, toView: viewAfter,
                               pagesRead: pages.count)
    }

    /// Reads the cache again (the core said the rows changed). The pages
    /// already read are read again at once, so rows on screen never blank.
    public func reload() {
        do {
            count = Int(try core.folderCount(path: path))
            listed = try core.folderListed(path: path)
        } catch {
            status = .failed(CoreErrors.message(error))
            return
        }
        let read = Array(pages.keys)
        pages = [:]
        for page in read { _ = entry(at: page * Self.pageSize) }
        generation += 1
    }

    /// Lists the folder on Hearth. The rows themselves come back through
    /// the core's `folder_changed`, which reloads this model.
    public func refresh() async {
        guard status != .refreshing else { return }
        status = .refreshing
        do {
            _ = try await core.refreshFolder(path: path)
            status = .idle
            // A first listing that found nothing changes no rows, so no
            // folder_changed comes: read the folder's state here.
            if !listed { reload() }
        } catch CoreError.Offline {
            status = .offline
        } catch CoreError.SignedOut, CoreError.Wiped {
            // The app model has heard signed_out (or wiped) and leaves this
            // screen.
            status = .idle
        } catch {
            status = .failed(CoreErrors.message(error))
        }
    }
}

/// The signed-in account's Files: one model per folder and place for the
/// session (going back finds it as it was left), the search, the
/// transfers, and the notice of a change Hearth refused.
@MainActor
@Observable
public final class FilesModel {
    /// A short message about something that could not be done, shown once.
    public var notice: String?
    public let search: SearchModel
    public let transfers: TransfersModel
    @ObservationIgnored private var folders: [String: FolderModel] = [:]
    @ObservationIgnored private var placeModels: [Place: PlaceModel] = [:]
    @ObservationIgnored let core: any HearthProtocol
    @ObservationIgnored private let budgets: Budgets

    init(core: any HearthProtocol, budgets: Budgets) {
        self.core = core
        self.budgets = budgets
        search = SearchModel(core: core)
        transfers = TransfersModel(core: core)
    }

    /// The folder at `path`, made on first use.
    public func folder(_ path: String) -> FolderModel {
        if let folder = folders[path] { return folder }
        let folder = FolderModel(core: core, path: path, budgets: budgets)
        folders[path] = folder
        return folder
    }

    /// A place other than My files, made on first use.
    public func place(_ place: Place) -> PlaceModel {
        if let m = placeModels[place] { return m }
        let m = PlaceModel(core: core, place: place)
        placeModels[place] = m
        return m
    }

    /// The top of the tree.
    public var root: FolderModel { folder("/") }

    /// The top's folders, from the cache (the sidebar's and the move
    /// picker's first level).
    public var places: [FileEntry] { subfolders(of: "/") }

    /// A folder's folders, from the cache (folders come first).
    public func subfolders(of path: String) -> [FileEntry] {
        let f = folder(path)
        return Array((0..<f.count).lazy.compactMap { f.entry(at: $0) }.prefix { $0.isDir })
    }

    /// Adds something shared with one to one's files.
    public func addToMyFiles(_ row: PlaceRow) async {
        await perform {
            _ = try await self.core.addToMyFiles(shareId: row.shareId)
            _ = try? await self.core.refreshList(list: .sharedWithMe)
        }
        place(.sharedWithMe).reload()
    }

    /// The sharing screen's model for an entry.
    public func sharing(_ entry: FileEntry) -> SharingModel {
        SharingModel(core: core, entry: entry)
    }

    /// The notice was shown.
    public func noticeSeen() {
        notice = nil
    }

    /// Reads every folder and place again (a transfer finished: rows'
    /// marks of what is on the device changed).
    func reloadShown() {
        for f in folders.values { f.reload() }
        for m in placeModels.values { m.reload() }
    }

    func folderChanged(_ path: String) {
        folders[path]?.reload()
        // Favourites, shares and kept files may show rows of that folder.
        for m in placeModels.values { m.reload() }
    }
}
