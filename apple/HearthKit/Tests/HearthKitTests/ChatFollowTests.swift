// The web's following rule as the Apple chat applies it (ChatFollow).

import Foundation
import Testing
@testable import HearthKit

struct ChatFollowTests {
    /// Following at the end of a chat scrolled to `top`, `below` 0.
    private func atEnd(_ top: CGFloat) -> (ChatFollow.Mark, ChatFollow.Place) {
        var mark = ChatFollow.Mark()
        let end = ChatFollow.Place(top: top, below: 0)
        _ = mark.follows(true, was: end, now: end, scrolled: true)
        return (mark, end)
    }

    @Test func aMoveUpStopsFollowingEvenWithinTheThreshold() {
        var (mark, end) = atEnd(1000)
        let on1 = mark.follows(true, was: end, now: .init(top: 988, below: 12), scrolled: true)
        #expect(!on1)
    }

    @Test func aSlowDragAddsUpToAMoveUp() {
        var (mark, was) = atEnd(1000)
        var on = true
        for i in 1...4 {
            let now = ChatFollow.Place(top: 1000 - 0.4 * CGFloat(i), below: 0.4 * CGFloat(i))
            on = mark.follows(on, was: was, now: now, scrolled: true)
            was = now
        }
        #expect(!on)
    }

    @Test func aChatGettingShorterAtItsEndKeepsFollowing() {
        var (mark, end) = atEnd(1000)
        // The keyboard put away: the scroll held at its end, further up.
        let on2 = mark.follows(true, was: end, now: .init(top: 700, below: 0), scrolled: true)
        #expect(on2)
    }

    @Test func wordsBelowLeaveItAsItWas() {
        var (mark, end) = atEnd(1000)
        let grown = ChatFollow.Place(top: 1000, below: 300)
        let on3 = mark.follows(true, was: end, now: grown, scrolled: false)
        #expect(on3)
        let on4 = mark.follows(false, was: end, now: grown, scrolled: false)
        #expect(!on4)
    }

    @Test func comingBackNearTheEndFollowsAgainButNotFarFromIt() {
        var (mark, _) = atEnd(1000)
        let up = ChatFollow.Place(top: 400, below: 600)
        let on5 = mark.follows(true, was: .init(top: 1000, below: 0), now: up, scrolled: true)
        #expect(!on5)
        let nearer = ChatFollow.Place(top: 800, below: 200)
        let on6 = mark.follows(false, was: up, now: nearer, scrolled: true)
        #expect(!on6)
        let on7 = mark.follows(false, was: nearer, now: .init(top: 970, below: 30), scrolled: true)
        #expect(on7)
    }

    @Test func aMoveUpNotScrolledByThePersonLeavesItFollowing() {
        var (mark, end) = atEnd(1000)
        // The keyboard put away or rows measured above: the offset moves
        // up with no hand on the chat, the end not in view.
        let moved = ChatFollow.Place(top: 700, below: 300)
        let on8 = mark.follows(true, was: end, now: moved, scrolled: false)
        #expect(on8)
        // The person's move up from there still stops it.
        let up = ChatFollow.Place(top: 690, below: 310)
        let on9 = mark.follows(true, was: moved, now: up, scrolled: true)
        #expect(!on9)
    }
}
