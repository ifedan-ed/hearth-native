// The web's following rule as the Apple chat applies it (ChatFollow).

import Foundation
import Testing
@testable import HearthKit

struct ChatFollowTests {
    /// Following at the end of a chat scrolled to `top`, `below` 0.
    private func atEnd(_ top: CGFloat) -> (ChatFollow.Mark, ChatFollow.Place) {
        var mark = ChatFollow.Mark()
        let end = ChatFollow.Place(top: top, below: 0)
        _ = mark.follows(true, was: end, now: end)
        return (mark, end)
    }

    @Test func aMoveUpStopsFollowingEvenWithinTheThreshold() {
        var (mark, end) = atEnd(1000)
        let on1 = mark.follows(true, was: end, now: .init(top: 988, below: 12))
        #expect(!on1)
    }

    @Test func aSlowDragAddsUpToAMoveUp() {
        var (mark, was) = atEnd(1000)
        var on = true
        for i in 1...4 {
            let now = ChatFollow.Place(top: 1000 - 0.4 * CGFloat(i), below: 0.4 * CGFloat(i))
            on = mark.follows(on, was: was, now: now)
            was = now
        }
        #expect(!on)
    }

    @Test func aChatGettingShorterAtItsEndKeepsFollowing() {
        var (mark, end) = atEnd(1000)
        // The keyboard put away: the scroll held at its end, further up.
        let on2 = mark.follows(true, was: end, now: .init(top: 700, below: 0))
        #expect(on2)
    }

    @Test func wordsBelowLeaveItAsItWas() {
        var (mark, end) = atEnd(1000)
        let grown = ChatFollow.Place(top: 1000, below: 300)
        let on3 = mark.follows(true, was: end, now: grown)
        #expect(on3)
        let on4 = mark.follows(false, was: end, now: grown)
        #expect(!on4)
    }

    @Test func comingBackNearTheEndFollowsAgainButNotFarFromIt() {
        var (mark, _) = atEnd(1000)
        let up = ChatFollow.Place(top: 400, below: 600)
        let on5 = mark.follows(true, was: .init(top: 1000, below: 0), now: up)
        #expect(!on5)
        let nearer = ChatFollow.Place(top: 800, below: 200)
        let on6 = mark.follows(false, was: up, now: nearer)
        #expect(!on6)
        let on7 = mark.follows(false, was: nearer, now: .init(top: 970, below: 30))
        #expect(on7)
    }

    @Test func rowsMeasuredAboveAtTheEndAreNoMoveUp() {
        var (mark, _) = atEnd(1000)
        // Landing at the end, the lazy stack measured rows it had guessed:
        // shorter, the offset moved up with them, the end not yet shown.
        let was = ChatFollow.Place(top: 1000, below: 0, height: 1800)
        let measured = ChatFollow.Place(top: 900, below: 40, height: 1740)
        let on8 = mark.follows(true, was: was, now: measured)
        #expect(on8)
        // The person's flick at the same time still counts.
        var (byHand, _) = atEnd(1000)
        let on9 = byHand.follows(true, was: was, now: measured, byHand: true)
        #expect(!on9)
        // And a move up from the new mark with the height held does.
        let up = ChatFollow.Place(top: 880, below: 60, height: 1740)
        let on10 = mark.follows(true, was: measured, now: up)
        #expect(!on10)
    }
}
