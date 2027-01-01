// The newest chats in the menu of Talk's icon held on the Home Screen, by
// name as in the notifications of new messages. Where the person has the
// phone never show what notifications say (Settings, Notifications, Show
// Previews: Never), the names stay out of the menu too, and only New chat
// is there.

import TalkKit
import UserNotifications

@MainActor
enum NewestChatsMenu {
    private static var chats: [TalkHomeMenu.Entry] = []

    /// The newest chats changed; none: signed out.
    static func set(_ newest: [TalkHomeMenu.Entry]) {
        chats = newest
        refresh()
    }

    /// Looks at the phone's setting again (Talk came to the front).
    static func refresh() {
        Task { @MainActor in
            let shown = await UNUserNotificationCenter.current().notificationSettings().showPreviewsSetting != .never
            // The chats as they are now, not as they were before the wait.
            HomeScreenMenu.set(TalkHomeMenu.items(chats, namesShown: shown))
        }
    }
}
