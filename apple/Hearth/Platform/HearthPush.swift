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
// The other way round, what the person does to a notification on the phone
// reaches Hearth: Hearth's pushes carry the category registered here, for
// which iOS tells the app when one is dismissed (swiped away, or its X).
// It does not promise that for a stack or everything cleared at once;
// those the bell finds by looking (the core's bellLook), which is why a
// push also wakes the app when it arrives.

#if os(iOS)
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

    /// The person dismissed or tapped one of Hearth's notifications (the
    /// signed-in app's bell, set at start).
    static var dismissed: (@MainActor (Int64) async -> Void)?
    /// Opens the place a tapped notification names.
    static var open: (@MainActor (String) -> Void)?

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
