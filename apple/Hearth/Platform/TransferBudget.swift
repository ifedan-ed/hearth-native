// The transfer budgets' test seam (test builds only): with
// HEARTH_TEST_TRANSFER_BUDGET=1 and HEARTH_TEST_TRANSFERS=background, a
// plain start downloads /Documents/Film.mp4 (64 MiB) through the
// background session and uploads it back, and logs both times
// (ci/apple/ui-tests.sh reads them: 40 MB/s down, 25 MB/s up).

import Foundation
import HearthCore
import HearthKit

enum TransferBudget {
    @MainActor
    static func runIfAsked(_ app: AppModel) async {
        #if HEARTH_TEST_SEAMS
        guard ProcessInfo.processInfo.environment["HEARTH_TEST_TRANSFER_BUDGET"] == "1",
              app.account != nil, let files = app.files else { return }
        let core = app.core
        do {
            _ = try await core.refreshFolder(path: "/Documents")
            guard let film = try core.fileEntry(path: "/Documents/Film.mp4") else { return }
            let dest = try files.stagingFile(named: "Film.mp4")
            let start = ContinuousClock.now
            let down = try core.downloadTo(path: film.path, dest: dest.path)
            guard await done(core, down) else { return }
            app.budgets.transferred(upload: false, bytes: film.size, in: ContinuousClock.now - start)
            let up = try core.upload(local: dest.path, owned: true, dir: "/Documents",
                                     name: "Film \(UUID().uuidString.prefix(8)).mp4", replace: false)
            let upStart = ContinuousClock.now
            guard await done(core, up) else { return }
            app.budgets.transferred(upload: true, bytes: film.size, in: ContinuousClock.now - upStart)
        } catch {
            return
        }
        #endif
    }

    /// Waits for a transfer to finish (two minutes at most).
    @MainActor
    private static func done(_ core: any HearthProtocol, _ id: Int64) async -> Bool {
        for _ in 0..<2400 {
            if let t = try? core.transfers().first(where: { $0.id == id }) {
                if t.state == .done { return true }
                if t.state != .queued { return false }
            }
            try? await Task.sleep(for: .milliseconds(50))
        }
        return false
    }
}
