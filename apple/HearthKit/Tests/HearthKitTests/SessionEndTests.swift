// The mark an extension leaves when it hears the session ended before the
// app does (SessionEnd): which mark is kept, and when the app acts on it.

import Testing
@testable import HearthKit

struct SessionEndTests {
    @Test func aWipeIsNeverReplacedByASignOut() {
        #expect(SessionEnd.mark(kept: nil, new: .signedOut) == .signedOut)
        #expect(SessionEnd.mark(kept: nil, new: .wiped) == .wiped)
        #expect(SessionEnd.mark(kept: .signedOut, new: .wiped) == .wiped)
        #expect(SessionEnd.mark(kept: .wiped, new: .signedOut) == .wiped)
    }

    @Test func theMarkIsReadBackAsWritten() {
        #expect(SessionEnd(rawValue: SessionEnd.signedOut.rawValue) == .signedOut)
        #expect(SessionEnd(rawValue: SessionEnd.wiped.rawValue) == .wiped)
        #expect(SessionEnd(rawValue: "") == nil)
    }

    @Test func aMarkOlderThanTheKeptSessionIsNotActedOn() {
        #expect(SessionEnd.applies(sessionKept: false))
        #expect(!SessionEnd.applies(sessionKept: true))
    }
}
