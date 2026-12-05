// The transfer budgets' test seam (test builds only): with
// HEARTH_TEST_TRANSFER_BUDGET=1 and HEARTH_TEST_TRANSFERS=background, a
// plain start downloads /Documents/Film.mp4 (64 MiB) through the
// background session and uploads it back, and logs both times
// (ci/apple/ui-tests.sh reads them: 40 MB/s down, 25 MB/s up), or the
// step it stopped at.

import Foundation
import HearthCore
import HearthKit

enum TransferBudget {
    @MainActor
    static func runIfAsked(_ app: AppModel) async {
        #if HEARTH_TEST_SEAMS
        guard ProcessInfo.processInfo.environment["HEARTH_TEST_TRANSFER_BUDGET"] == "1" else { return }
        // Every way out before both times are logged says where it stopped
        // (budget transfer-stopped at=STEP): a run with no measurement
        // reads as its cause, never as silence (a stand-in restarted under
        // the harness had the app signed out, and nothing said so).
        let budgets = app.budgets
        guard app.account != nil, let files = app.files else { return budgets.transferStopped(at: "signed-out") }
        let core = app.core
        var step = "list"
        do {
            _ = try await core.refreshFolder(path: "/Documents")
            step = "find"
            guard let film = try core.fileEntry(path: "/Documents/Film.mp4") else { return budgets.transferStopped(at: step) }
            step = "staging"
            let dest = try files.stagingFile(named: "Film.mp4")
            step = "down"
            let start = ContinuousClock.now
            let down = try core.downloadTo(path: film.path, dest: dest.path)
            if let end = await ended(core, down) { return budgets.transferStopped(at: "down-\(end)") }
            budgets.transferred(upload: false, bytes: film.size, in: ContinuousClock.now - start)
            step = "up"
            let up = try core.upload(local: dest.path, owned: true, dir: "/Documents",
                                     name: "Film \(UUID().uuidString.prefix(8)).mp4", replace: false)
            let upStart = ContinuousClock.now
            if let end = await ended(core, up) { return budgets.transferStopped(at: "up-\(end)") }
            budgets.transferred(upload: true, bytes: film.size, in: ContinuousClock.now - upStart)
        } catch {
            budgets.transferStopped(at: step)
        }
        #endif
    }

    /// Waits for a transfer to finish (two minutes at most): nil when it
    /// is done, else how it ended (its state, or `timeout`).
    @MainActor
    private static func ended(_ core: any HearthProtocol, _ id: Int64) async -> String? {
        for _ in 0..<2400 {
            if let t = try? core.transfers().first(where: { $0.id == id }) {
                switch t.state {
                case .done: return nil
                case .queued: break
                case .failed: return "failed"
                case .conflict: return "conflict"
                case .cancelled: return "cancelled"
                }
            }
            try? await Task.sleep(for: .milliseconds(50))
        }
        return "timeout"
    }
}
