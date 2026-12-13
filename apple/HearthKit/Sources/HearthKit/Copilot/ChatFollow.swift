// The web's rule for following a chat's end while an answer is written
// (Thread.tsx), with its numbers, so the three platforms behave alike
// (Android: copilot/ChatFollow.kt): the chat follows only while the
// person is at the end, within `near`; any move up stops it until they
// come back near the end or tap Jump to latest. The Copilot's chat view
// feeds it each change of its scroll's geometry.

import Foundation

public enum ChatFollow {
    /// How near the end counts as at it: the web's 40 px, in points.
    public static let near: CGFloat = 40

    /// What the rule reads of the scroll's geometry.
    public struct Place: Equatable, Sendable {
        /// How far the chat is scrolled from its top.
        public var top: CGFloat
        /// How much of the chat lies below the view (0 or less: its end
        /// is in view).
        public var below: CGFloat

        public init(top: CGFloat, below: CGFloat) {
            self.top = top
            self.below = below
        }

        /// The end is in view (a point's rounding aside).
        public var atEnd: Bool { below <= 1 }
    }

    /// What a move up is measured from: the furthest down the chat was
    /// since the last move up, so a slow drag (half a point a frame at
    /// 120 Hz) adds up to one rather than going unseen frame by frame.
    public struct Mark: Sendable {
        var top: CGFloat = 0

        public init() {}

        /// Whether the chat follows after its geometry went from `was` to
        /// `now` (the web's scroll handler): a move up of more than a
        /// point stops it, unless the chat only got shorter and holds at
        /// its end (the keyboard put away, a row taken off its foot); a
        /// move down that ends within `near` of the end starts it again;
        /// anything else (words, the keyboard shown) leaves it as it was.
        public mutating func follows(_ follows: Bool, was: Place, now: Place) -> Bool {
            if now.top < top - 1 {
                top = now.top
                return now.atEnd ? follows : false
            }
            top = max(top, now.top)
            if now.top > was.top, now.below <= ChatFollow.near { return true }
            return follows
        }
    }
}
