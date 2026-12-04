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

    @Test func anyOtherErrorIsNotPassedThrough() {
        #expect(ProviderFailure.of(URLError(.badURL)) == .cannotSynchronize)
    }
}
