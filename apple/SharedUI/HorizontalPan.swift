// A sideways pan for swipes on rows and bubbles (Hearth's file rows,
// Hearth Talk's reply swipe), shared by both apps.

import SwiftUI

#if os(iOS)
import UIKit

/// A pan that begins only when it starts sideways (its velocity mostly
/// horizontal), for a row's swipes: UIKit then cancels the touches of the
/// views under it (the row's button), and a vertical pan is left to the
/// scroll view. `changed` hears the sideways distance as it moves, `ended`
/// the last one (also when the system cancels the pan).
struct HorizontalPan: UIGestureRecognizerRepresentable {
    let changed: (CGFloat) -> Void
    let ended: (CGFloat) -> Void
    /// Recognised beside the other gestures on the way (the scroll view's
    /// pan, a context menu's press) rather than after them: Talk's reply
    /// swipe on a bubble inside the chat's scroll view never began without
    /// it (Maintainer, 2026-12-08: "you can't swipe to reply"). A row of a
    /// list leaves it off, so its swipe still takes the touches for itself.
    var simultaneous = false

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = UIPanGestureRecognizer()
        pan.delegate = context.coordinator
        return pan
    }

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Starts { Starts(simultaneous: simultaneous) }

    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        let x = pan.translation(in: pan.view).x
        switch pan.state {
        case .changed: changed(x)
        case .ended, .cancelled, .failed: ended(x)
        default: break
        }
    }

    /// Lets the pan begin only sideways.
    @MainActor
    final class Starts: NSObject, UIGestureRecognizerDelegate {
        let simultaneous: Bool

        init(simultaneous: Bool) {
            self.simultaneous = simultaneous
        }

        func gestureRecognizer(_ recognizer: UIGestureRecognizer,
                               shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
            simultaneous
        }

        func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
            guard let pan = recognizer as? UIPanGestureRecognizer else { return false }
            let v = pan.velocity(in: pan.view)
            return abs(v.x) > abs(v.y) * 1.5
        }
    }
}
#endif
