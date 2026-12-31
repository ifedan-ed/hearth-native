// Talk on an iPhone stays upright, as chat apps do. The iPhone Duo opened is
// the exception: its inner screen lies on its side when the phone is held
// upright, so there Talk turns with the phone, as it does on iPad.

import SwiftUI
import UIKit

/// Which ways up Talk may be.
@MainActor
enum OpenScreen {
    /// A phone's screen that is wide and high both: only a foldable's inner
    /// one (the large iPhones on their side are not high).
    static func ways(for window: UIWindow?) -> UIInterfaceOrientationMask {
        if UIDevice.current.userInterfaceIdiom == .pad { return .all }
        guard let traits = window?.traitCollection, traits.horizontalSizeClass == .regular,
              traits.verticalSizeClass == .regular else { return .portrait }
        return .allButUpsideDown
    }
}

/// Has iOS ask `OpenScreen.ways` again when the phone is opened or closed.
struct TurnsWhenOpen: ViewModifier {
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.verticalSizeClass) private var height

    func body(content: Content) -> some View {
        content.onChange(of: [width, height], initial: true) {
            for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                for window in scene.windows {
                    // What covers the chats (a call, a meeting) is asked too.
                    var screen = window.rootViewController
                    while let shown = screen {
                        shown.setNeedsUpdateOfSupportedInterfaceOrientations()
                        screen = shown.presentedViewController
                    }
                }
            }
        }
    }
}
