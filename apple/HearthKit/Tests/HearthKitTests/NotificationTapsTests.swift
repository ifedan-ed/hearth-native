// A tapped notification's link: followed at once in a started app, held
// for one the tap itself starts.

import Testing
@testable import HearthKit

@MainActor
struct NotificationTapsTests {
    @Test func aTapInAStartedAppIsFollowedAtOnce() {
        let taps = NotificationTaps()
        var seen: [String] = []
        taps.follow = { seen.append($0) }
        taps.tapped("/files/id/45")
        taps.tapped("")
        #expect(seen == ["/files/id/45"])
    }

    @Test func aTapThatStartsTheAppIsFollowedOnceItHasStarted() {
        let taps = NotificationTaps()
        var seen: [String] = []
        taps.tapped("/files/shared")
        taps.tapped("/calendar")
        taps.follow = { seen.append($0) }
        #expect(seen == ["/calendar"])
        // Started again over another server: nothing is followed twice.
        taps.follow = { seen.append($0) }
        #expect(seen == ["/calendar"])
    }
}
