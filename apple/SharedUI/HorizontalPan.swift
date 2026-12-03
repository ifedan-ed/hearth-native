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

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = UIPanGestureRecognizer()
        pan.delegate = context.coordinator
        return pan
    }

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Starts { Starts() }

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
        func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
            guard let pan = recognizer as? UIPanGestureRecognizer else { return false }
            let v = pan.velocity(in: pan.view)
            return abs(v.x) > abs(v.y) * 1.5
        }
    }
}
#endif
