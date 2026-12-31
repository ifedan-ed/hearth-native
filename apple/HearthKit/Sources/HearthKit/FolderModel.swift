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

    /// How far the list is scrolled, for the app's other frame to go on
    /// from (FrameTurn).
    @ObservationIgnored public var scrolledTo: CGFloat = 0

    @ObservationIgnored private var pages: [Int: [FileEntry]] = [:]
    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let budgets: Budgets
    /// The order rows are read in, asked at each page's read (the core
    /// orders them from an index per sort); Files reloads every folder
    /// when it changes.
    @ObservationIgnored private let sort: @MainActor () -> FileSort
    /// When the model was made, until its first row is drawn from the cache.
    @ObservationIgnored private var openedAt: ContinuousClock.Instant?
    /// From the model being made to its view on screen.
    @ObservationIgnored private var viewAfter: Duration?

    init(core: any HearthProtocol, path: String, budgets: Budgets, sort: @escaping @MainActor () -> FileSort = { .byName }) {
        self.core = core
        self.path = path
        self.budgets = budgets
        self.sort = sort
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
            pages[page] = try? core.folderPage(path: path, sort: sort(), offset: offset, limit: UInt64(Self.pageSize))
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

extension FileSort {
    /// By name, A to Z, folders first: the order Files opens with, and the
    /// one the system's file browser and the pickers are given.
    public static var byName: FileSort { FileSort(key: .name, descending: false, foldersFirst: true) }
}

/// The signed-in account's Files: one model per folder and place for the
/// session (going back finds it as it was left), the search, the
/// transfers, the sort, and the notice of a change Hearth refused.
///
/// The sort is the core's, kept in the account's store on this device:
/// one for every list but Recent, which keeps its own (newest first until
/// the person picks another). Changing it reads every list again.
@MainActor
@Observable
public final class FilesModel {
    /// A short message about something that could not be done, shown once.
    public var notice: String?
    public let search: SearchModel
    public let transfers: TransfersModel
    /// Hearth's trash (the Trash place).
    public let trash: TrashModel
    /// The order of every list but Recent (folders, Favourites, Shared,
    /// Offline, the search).
    public private(set) var filesSort: FileSort
    /// Recent's own order.
    public private(set) var recentSort: FileSort
    @ObservationIgnored private var folders: [String: FolderModel] = [:]
    @ObservationIgnored private var placeModels: [Place: PlaceModel] = [:]
    /// Home's lists, in Hearth's own order (the newest recent files).
    @ObservationIgnored private var homeModels: [Place: PlaceModel] = [:]
    @ObservationIgnored let core: any HearthProtocol
    @ObservationIgnored private let budgets: Budgets
    /// Told when a place was read again from Hearth (the app model passes
    /// it on to the system's search index).
    @ObservationIgnored private let listsRead: @MainActor () -> Void

    init(core: any HearthProtocol, budgets: Budgets, listsRead: @escaping @MainActor () -> Void = {}) {
        self.core = core
        self.budgets = budgets
        self.listsRead = listsRead
        filesSort = (try? core.filesSort(scope: .files)) ?? .byName
        recentSort = (try? core.filesSort(scope: .recent)) ?? FileSort(key: .modified, descending: true, foldersFirst: true)
        search = SearchModel(core: core)
        transfers = TransfersModel(core: core)
        trash = TrashModel(core: core)
        search.sort = { [weak self] in self?.filesSort ?? .byName }
    }

    /// The folders on screen, each counted once per view showing it (a
    /// folder can show in two columns at once).
    @ObservationIgnored private var onScreen: [String: Int] = [:]

    /// A folder's view came on screen: while the app is in front, the core
    /// lists it again whenever Hearth says files changed, and the rows
    /// come back through `folder_changed`.
    public func folderShown(_ path: String) {
        onScreen[path, default: 0] += 1
        core.filesWatch(owner: Self.watchOwner, paths: onScreen.keys.sorted())
    }

    /// A folder's view left the screen.
    public func folderHidden(_ path: String) {
        guard let n = onScreen[path] else { return }
        onScreen[path] = n > 1 ? n - 1 : nil
        core.filesWatch(owner: Self.watchOwner, paths: onScreen.keys.sorted())
    }

    /// The app's name for its folders on screen, to the core (the File
    /// Provider extension shows its own and is a process of its own).
    static let watchOwner = "app"

    /// The folder at `path`, made on first use.
    public func folder(_ path: String) -> FolderModel {
        if let folder = folders[path] { return folder }
        let folder = FolderModel(core: core, path: path, budgets: budgets) { [weak self] in self?.filesSort ?? .byName }
        folders[path] = folder
        return folder
    }

    /// A place other than My files, made on first use, in its sort.
    public func place(_ place: Place) -> PlaceModel {
        if let m = placeModels[place] { return m }
        let m = PlaceModel(core: core, place: place, refreshed: listsRead) { [weak self] in self?.sort(for: place) }
        placeModels[place] = m
        return m
    }

    /// A place as Home shows it: in Hearth's order.
    public func homePlace(_ place: Place) -> PlaceModel {
        if let m = homeModels[place] { return m }
        let m = PlaceModel(core: core, place: place, refreshed: listsRead) { nil }
        homeModels[place] = m
        return m
    }

    /// The folders from the top down to `dir`, without the top itself:
    /// "/A/B" is ["/A", "/A/B"], the top is none. What a folder picker's
    /// stack holds to open in `dir` with the way back up.
    public nonisolated static func ancestors(of dir: String) -> [String] {
        let parts = dir.split(separator: "/")
        return parts.indices.map { "/" + parts[...$0].joined(separator: "/") }
    }

    /// A favourite was marked or unmarked here: the Favourites lists that
    /// are open (the place, Home's) read the device's rows again, then
    /// Hearth's.
    func favouritesChanged() async {
        let open = [placeModels[.favourites], homeModels[.favourites]].compactMap { $0 }
        for m in open { m.reload() }
        for m in open { await m.refresh() }
    }

    /// The sort `place` is shown in (Recent its own; My files and the
    /// rest the Files sort).
    public func sort(for place: Place) -> FileSort {
        place == .recent ? recentSort : filesSort
    }

    /// Picks `place`'s sort: the core keeps it, every list is read again.
    public func setSort(_ sort: FileSort, for place: Place) {
        let scope: SortScope = place == .recent ? .recent : .files
        if scope == .recent { recentSort = sort } else { filesSort = sort }
        do {
            try core.setFilesSort(scope: scope, sort: sort)
        } catch {
            tell(error)
        }
        for f in folders.values { f.reload() }
        for m in placeModels.values { m.reload() }
        search.reread()
    }

    /// A kept file's download under way or waiting: its share done, 0 to
    /// 1 (nil when none is queued for `entry`).
    public func fetched(_ entry: FileEntry) -> Double? {
        guard entry.onDevice == .fetching else { return nil }
        guard let t = transfers.items.first(where: { $0.kind == .download && $0.remote == entry.path && $0.state == .queued }) else { return 0 }
        return transfers.fraction(t)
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
        for m in homeModels.values { m.reload() }
    }

    func folderChanged(_ path: String) {
        folders[path]?.reload()
        // Favourites, shares and kept files may show rows of that folder.
        for m in placeModels.values { m.reload() }
        for m in homeModels.values { m.reload() }
    }
}
