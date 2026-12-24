// What Hearth Talk holds for the account outside the core's folder, and
// its removal when the session ends. The core has already deleted the
// session, the store with the chats, Talk's keys and its opened media.
//
// - Every sign-out, by the person or by Hearth: the notifications on the
//   screen, the chats in the Home Screen's menu (by the app model's own
//   word, TalkAppModel.onNewestChats) and the caches and temporary files (photos, voice notes and
//   files picked for sending).
// - A remote wipe (401 `device_wiped`): those, then every Keychain item
//   of Talk's service and the settings (AppDataWipe, shared with Hearth).

import Foundation
import UserNotifications

@MainActor
enum TalkWipe {
    static func sessionEnded(wiped: Bool) {
        let notifications = UNUserNotificationCenter.current()
        notifications.removeAllDeliveredNotifications()
        notifications.removeAllPendingNotificationRequests()
        if wiped { AppDataWipe.run() } else { AppDataWipe.caches() }
    }
}
