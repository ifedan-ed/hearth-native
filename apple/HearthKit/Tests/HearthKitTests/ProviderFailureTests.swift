// The File Provider's failures as the Files app reads them: every core
// error becomes one of the Files app's own cases (an error of any other
// kind is shown as "unknown error").

import Foundation
import HearthCore
import Testing
@testable import HearthKit

struct ProviderFailureTests {
    @Test func everyCoreErrorIsAFilesAppCase() {
        #expect(ProviderFailure.of(CoreError.Offline) == .serverUnreachable)
        #expect(ProviderFailure.of(CoreError.SignedOut) == .notAuthenticated)
        #expect(ProviderFailure.of(CoreError.Wiped) == .notAuthenticated)
        #expect(ProviderFailure.of(CoreError.UpdateRequired) == .cannotSynchronize)
        #expect(ProviderFailure.of(CoreError.Internal(message: "store")) == .cannotSynchronize)
    }

    @Test func hearthsRefusalsByStatus() {
        func refused(_ status: UInt16) -> ProviderFailure {
            ProviderFailure.of(CoreError.Refused(status: status, code: "x", message: "x"))
        }
        #expect(refused(401) == .notAuthenticated)
        #expect(refused(403) == .cannotSynchronize)
        #expect(refused(404) == .noSuchItem)
        #expect(refused(410) == .noSuchItem)
        #expect(refused(409) == .filenameCollision)
        #expect(refused(507) == .insufficientQuota)
        #expect(refused(502) == .serverUnreachable)
    }

    /// Only an upload Hearth took is reported as saved: one that failed
    /// (quota, a read-only share) or still waits was once reported as
    /// saved too.
    @Test func onlyAFinishedUploadIsSaved() {
        #expect(ProviderFailure.afterUpload(.done) == nil)
        #expect(ProviderFailure.afterUpload(.queued) == .serverUnreachable)
        #expect(ProviderFailure.afterUpload(.failed) == .cannotSynchronize)
        #expect(ProviderFailure.afterUpload(.conflict) == .cannotSynchronize)
        #expect(ProviderFailure.afterUpload(.cancelled) == .givenUp)
        #expect(ProviderFailure.afterUpload(nil) == .cannotSynchronize)
    }

    /// A repeated request to create a file finds the upload queued the
    /// first time (waiting or failed, to that path); anything else, and a
    /// finished one, is not it.
    @Test func aRepeatedCreateGoesOnWithItsUpload() {
        func transfer(_ id: Int64, _ kind: TransferKind, _ remote: String, _ state: TransferState) -> TransferInfo {
            TransferInfo(id: id, kind: kind, remote: remote, name: "", size: 1, done: 0, state: state, error: "", purpose: "")
        }
        let all = [
            transfer(1, .download, "/a.txt", .queued),
            transfer(2, .upload, "/a.txt", .done),
            transfer(3, .upload, "/b.txt", .queued),
            transfer(4, .upload, "/a.txt", .failed),
        ]
        #expect(ProviderRetry.waitingUpload(to: "/a.txt", in: all) == 4)
        #expect(ProviderRetry.waitingUpload(to: "/b.txt", in: all) == 3)
        #expect(ProviderRetry.waitingUpload(to: "/c.txt", in: all) == nil)
    }

    /// The Files app asks for a change again until it is told it is saved:
    /// the same change finds its one upload whatever became of it (a
    /// cancelled one too, which came back as a new upload each time); a
    /// new change, another item and another account do not.
    @Test @MainActor func aChangeAskedForAgainFindsItsUpload() throws {
        let core = FakeCore()
        core.kept = account(1)
        let store = MemoryStore()
        func asked(_ item: String, _ stamp: String) throws -> Int64? {
            try ProviderRetry.asked(item, stamp: stamp, core: core, store: store)?.id
        }
        #expect(try asked("temporary-1", "") == nil)
        ProviderRetry.remember(7, "temporary-1", stamp: "", core: core, store: store)
        ProviderRetry.remember(8, "42", stamp: "base|10|99", core: core, store: store)
        for state in [TransferState.queued, .failed, .conflict, .cancelled, .done] {
            core.transferList = [7, 8].map {
                TransferInfo(id: $0, kind: .upload, remote: "/a", name: "a", size: 1, done: 0, state: state, error: "", purpose: "")
            }
            #expect(try asked("temporary-1", "") == 7)
            #expect(try asked("42", "base|10|99") == 8)
        }
        #expect(try asked("42", "base|11|100") == nil, "another edit is a new upload")
        #expect(try asked("temporary-2", "") == nil)
        core.kept = account(2)
        #expect(try asked("temporary-1", "") == nil)
        core.kept = account(1)
        ProviderRetry.remember(nil, "temporary-1", stamp: "", core: core, store: store)
        #expect(try asked("temporary-1", "") == nil)
    }

    @Test func oneEditHasOneStamp() throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: file) }
        try Data("one".utf8).write(to: file)
        let first = ProviderRetry.stamp(base: Data("e1".utf8), contents: file)
        #expect(ProviderRetry.stamp(base: Data("e1".utf8), contents: file) == first)
        #expect(ProviderRetry.stamp(base: Data("e2".utf8), contents: file) != first)
        try Data("longer".utf8).write(to: file)
        #expect(ProviderRetry.stamp(base: Data("e1".utf8), contents: file) != first)
    }

    @Test func anyOtherErrorIsNotPassedThrough() {
        #expect(ProviderFailure.of(URLError(.badURL)) == .cannotSynchronize)
    }
}
