// Hearth's own notifications on iPhone and iPad (APNs, straight from
// Hearth): the system's question asked once signed in, and the device's
// token given to Hearth (Hearth.register_push) at every start, sign-in and
// return to the front, and whenever the system hands out a new one, so a
// session that ended (its push devices go with it) is registered again.
// Before this the app never asked for a token: no alert, no badge push
// ever reached it (2026-12-07). Test builds ask nothing (the system's
// question would cover the UI tests' screens).
//
// Hearth also pushes silently when notifications were read or removed
// somewhere (the unread count as the badge, and content-available): the
// system then gives the app a moment behind (the remote-notification
// background mode), and `woke` has the bell read Hearth's list, so what
// the phone still shows of those is withdrawn (PhoneBell). The system
// decides whether to wake the app, and never wakes one the person swiped
// away; the bell does the same reading whenever the app is next opened.
//
// The other way round, one the person dismisses on the phone is read on
// Hearth: iOS tells the app of it for pushes of the category registered
// here, which Hearth's name. One the person taps opens its place (its
// link), the app closed or not.

#if os(iOS)
import HearthKit
import UIKit
import UserNotifications

@MainActor
enum HearthPush {
    /// The device's token (hex), once the system has given it.
    private static var token: String?
    /// Gives a token to the signed-in Hearth.
    private static var register: ((String) -> Void)?

    /// Reads Hearth's notifications now (the signed-in app's bell, set at
    /// start); answers whether Hearth answered.
    static var refreshBell: (@MainActor () async -> Bool)?

    /// The person dismissed one of Hearth's notifications (the signed-in
    /// app's bell, set at start).
    static var dismissed: (@MainActor (Int64) async -> Void)?

    /// The links of tapped notifications (followed from the app's start).
    static let taps = NotificationTaps()

    #if HEARTH_TEST_SEAMS
    /// The UI tests' notification (HEARTH_TEST_NOTIFICATION): the first of
    /// the stand-in's bell with this link, shown by the system itself some
    /// seconds after the app went behind, as Hearth's push is. Not counted
    /// from the start: on a slow simulator it then came with the app still
    /// in front, where the system shows none.
    static func showTestNotification(link: String) async {
        guard (try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .badge, .sound])) == true else { return }
        let content = UNMutableNotificationContent()
        content.title = "Hearth"
        content.body = "Test notification"
        content.categoryIdentifier = "bell"
        content.userInfo = ["id": 3, "link": link]
        let request = UNNotificationRequest(identifier: "test", content: content,
                                            trigger: UNTimeIntervalNotificationTrigger(timeInterval: 3, repeats: false))
        while UIApplication.shared.applicationState != .background {
            try? await Task.sleep(for: .milliseconds(200))
        }
        UNUserNotificationCenter.current().add(request, withCompletionHandler: nil)
    }
    #endif

    /// The category of Hearth's pushes (internal/push's bellCategory).
    static func registerCategory() {
        UNUserNotificationCenter.current().setNotificationCategories([
            UNNotificationCategory(identifier: "bell", actions: [], intentIdentifiers: [], options: .customDismissAction),
        ])
    }

    /// A push reached the running app (AppDelegate): Hearth's silent one
    /// behind, or any of Hearth's in front.
    static func woke() async -> UIBackgroundFetchResult {
        guard let refreshBell else { return .noData }
        return await refreshBell() ? .newData : .failed
    }

    /// APNs' environment of this build (Info.plist, HearthApnsEnvironment:
    /// "development" for Debug, "production" otherwise).
    static var environment: String {
        Bundle.main.object(forInfoDictionaryKey: "HearthApnsEnvironment") as? String ?? ""
    }

    /// Signed in, in front: asks (once; the system remembers the answer)
    /// and has the system hand out the token; `register` gives it to Hearth
    /// now if known, and each time it changes.
    static func start(register: @escaping (String) -> Void) {
        #if HEARTH_TEST_SEAMS
        return
        #else
        Self.register = register
        if let token { register(token) }
        Task {
            _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .badge, .sound])
            UIApplication.shared.registerForRemoteNotifications()
        }
        #endif
    }

    /// Signed out: nothing is given to Hearth until the next sign-in.
    static func stop() {
        register = nil
    }

    /// The system's token (AppDelegate).
    static func received(_ data: Data) {
        let hex = data.map { String(format: "%02x", $0) }.joined()
        token = hex
        register?(hex)
    }
}
#endif
