// The menu of the app's icon held on the Home Screen, the system's side,
// for Hearth and Hearth Talk (iPhone and iPad; a Mac has none): the items
// the running app adds after Info.plist's own, and the item the person
// picks. The system hands a pick to the window's scene: with the app
// closed as the scene is made, before the app model may be there, else to
// the scene's delegate. Both go through `picked`, which holds it until
// the app follows. What the items are is HearthKit's (HomeMenu) and
// TalkKit's (TalkHomeMenu).

#if os(iOS)
import HearthKit
import UIKit

@MainActor
enum HomeScreenMenu {
    /// The items picked, followed from the app's start.
    static let picked = Pending<HomeMenuItem>()

    /// The items' value in the system's own item.
    private static let value = "value"
    /// What the menu is to hold.
    private static var wanted: [HomeMenuItem] = []

    /// Puts `items` after the fixed ones. A moment later, as the app's
    /// start may ask before UIKit's application is there; the last asked
    /// for stands.
    static func set(_ items: [HomeMenuItem]) {
        wanted = items
        Task { @MainActor in UIApplication.shared.shortcutItems = wanted.map(system) }
    }

    /// The window's scene, with a delegate that hears of a pick; `options`
    /// holds the pick that started the app. (SwiftUI keeps its own part
    /// of the scene and passes the delegate's calls on.)
    static func scene(for session: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: nil, sessionRole: session.role)
        if session.role == .windowApplication {
            configuration.delegateClass = HomeScreenMenuScene.self
            if let item = options.shortcutItem { picked.asked(ours(item)) }
        }
        return configuration
    }

    fileprivate static func ours(_ item: UIApplicationShortcutItem) -> HomeMenuItem {
        HomeMenuItem(type: item.type, title: item.localizedTitle, value: item.userInfo?[value] as? String)
    }

    private static func system(_ item: HomeMenuItem) -> UIApplicationShortcutItem {
        UIApplicationShortcutItem(type: item.type, localizedTitle: item.title, localizedSubtitle: nil,
                                  icon: UIApplicationShortcutIcon(templateImageName: item.icon),
                                  userInfo: item.value.map { [value: $0 as NSString] })
    }
}

/// The window scene's delegate, for the picks while the app runs.
final class HomeScreenMenuScene: NSObject, UIWindowSceneDelegate {
    func windowScene(_ windowScene: UIWindowScene, performActionFor shortcutItem: UIApplicationShortcutItem,
                     completionHandler: @escaping (Bool) -> Void) {
        HomeScreenMenu.picked.asked(HomeScreenMenu.ours(shortcutItem))
        completionHandler(true)
    }
}
#endif
