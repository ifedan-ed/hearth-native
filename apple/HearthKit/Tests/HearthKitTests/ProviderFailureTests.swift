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
        #expect(ProviderFailure.afterUpload(.cancelled) == .cannotSynchronize)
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

    @Test func anyOtherErrorIsNotPassedThrough() {
        #expect(ProviderFailure.of(URLError(.badURL)) == .cannotSynchronize)
    }
}
