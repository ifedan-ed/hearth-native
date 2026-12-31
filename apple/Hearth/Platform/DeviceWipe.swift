// Hearth wiped this device (O9, 401 `device_wiped`): everything the app
// holds for the account goes, then sign-in shows. The core has already
// deleted the session, its store, the copies, offline files and
// thumbnails (its account folders in the App Group); this deletes the
// rest: the Keychain items of the app's service, the URL cache, the app's
// caches and temporary files and its settings (AppDataWipe, shared with
// Hearth Talk), the File Provider domain (the system deletes its items
// with it), what Spotlight holds of the account's files, the newest file
// in the Home Screen's menu of the icon, and the web places' cookies and
// storage. A plain 401 (`unauthorized`) is a
// sign-out: the core's own deletion, the domain, the web session,
// Spotlight's notes, the notifications shown and the caches go
// (AppModel, Startup).
//
// When the File Provider extension is the process that heard of the
// session's end, it can do none of this: it leaves a mark
// (SessionEndMark) and `afterExtension` does it at the app's next start.

import Foundation
import HearthKit
import UserNotifications
import WebKit

@MainActor
enum DeviceWipe {
    static func run() {
        AppDataWipe.run()
        FilesDomain.signedOut()
        // What Spotlight holds of the account's files (the running app's
        // index; nil before a server is kept).
        SystemSearch.shared?.clear()
        forgetHomeScreen()
        forgetWebData()
        // The share sheet's last folders (the App Group's shared values).
        GroupSettings().removeAll(prefix: ShareToFiles.storePrefix)
        forgetFilesRequests()
        forgetShown()
    }

    /// Hearth's notifications on the lock screen and in Notification
    /// Centre, and the number on the icon: they go at every end of a
    /// session, with the rest of what the person was shown.
    static func forgetShown() {
        let notifications = UNUserNotificationCenter.current()
        notifications.removeAllDeliveredNotifications()
        Task { try? await notifications.setBadgeCount(0) }
    }

    /// Which upload answers which request of the Files app: gone at every
    /// end of a session, as the uploads are. The next sign-in numbers its
    /// transfers from the start, and an old number would name another's.
    static func forgetFilesRequests() {
        GroupSettings().removeAll(prefix: ProviderRetry.storePrefix)
    }

    /// At start, before the core is made: the session ended while only the
    /// extension ran. A wipe is run whole; a sign-out removes what the
    /// app's own sign-out removes outside the core (the Files domain with
    /// its materialised files, the web places' data, Spotlight's notes).
    static func afterExtension() {
        guard let end = SessionEndMark.take() else { return }
        let kept = (try? LaunchSettings.value("HearthKeychainGroup")).map { KeychainStore(group: $0).get(key: "session") != nil } ?? false
        guard SessionEnd.applies(sessionKept: kept) else { return }
        switch end {
        case .wiped: run()
        case .signedOut:
            FilesDomain.signedOut()
            forgetFilesRequests()
            forgetHomeScreen()
            forgetWebData()
            forgetShown()
            AppDataWipe.caches()
        }
        NoteSpotlight().removeAll()
    }

    /// The newest files in the Home Screen's menu of the icon and in the
    /// widget.
    private static func forgetHomeScreen() {
        #if os(iOS)
        HomeScreenMenu.set([])
        WidgetFiles.set(nil)
        #endif
    }

    private static func forgetWebData() {
        WKWebsiteDataStore.default().removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) {}
    }
}
