// Search in Files: names on the device at once, then Hearth's answer.

import Foundation
import HearthCore
import Observation

/// What the search field found. The device's names (every folder seen)
/// show as the person types; after a pause, Hearth is asked, and its
/// answer, which also finds what the device never listed, follows below.
@MainActor
@Observable
public final class SearchModel {
    /// How long typing pauses before Hearth is asked.
    public static let pause = Duration.milliseconds(350)

    public private(set) var query = ""
    /// On the device.
    public private(set) var here: [FileEntry] = []
    /// On Hearth, not already in `here`.
    public private(set) var hearth: [FileEntry] = []
    public private(set) var status: FolderModel.Status = .idle
    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private var asking: Task<Void, Never>?
    /// The order results are shown in (Files' sort, set by FilesModel).
    @ObservationIgnored var sort: @MainActor () -> FileSort = { .byName }

    init(core: any HearthProtocol) {
        self.core = core
    }

    /// The field's text changed.
    public func search(_ text: String) {
        query = text
        asking?.cancel()
        let q = text.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else {
            here = []
            hearth = []
            status = .idle
            return
        }
        here = (try? core.searchHere(q: q, sort: sort(), limit: 50)) ?? []
        asking = Task { [weak self] in
            try? await Task.sleep(for: Self.pause)
            guard !Task.isCancelled else { return }
            await self?.askHearth(q)
        }
    }

    /// Reads both halves again from the device (the sort changed).
    func reread() {
        let q = query.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return }
        here = (try? core.searchHere(q: q, sort: sort(), limit: 50)) ?? []
        hearth = hearthRows(seen: Set(here.map(\.path)))
    }

    /// Hearth's last answer as the device keeps it, in the sort, without
    /// what the device's half already shows.
    private func hearthRows(seen: Set<String>) -> [FileEntry] {
        let rows = (try? core.listPage(list: .search, sort: sort(), offset: 0, limit: 100)) ?? []
        return rows.map(\.entry).filter { !seen.contains($0.path) }
    }

    /// Asks Hearth now (the field's submit).
    public func askHearth(_ q: String) async {
        status = .refreshing
        do {
            _ = try await core.searchHearth(q: q)
            guard q == query.trimmingCharacters(in: .whitespaces) else { return }
            let seen = Set(here.map(\.path))
            hearth = hearthRows(seen: seen)
            status = .idle
        } catch CoreError.Offline {
            status = .offline
        } catch {
            status = .failed(CoreErrors.message(error))
        }
    }
}
