// Hearth's own notifications on iPhone and iPad (APNs, straight from
// Hearth): the system's question asked once signed in, and the device's
// token given to Hearth (Hearth.register_push) at every start, sign-in and
// return to the front, and whenever the system hands out a new one, so a
// session that ended (its push devices go with it) is registered again.
// Before this the app never asked for a token: no alert, no badge push
// ever reached it (2026-12-07). Test builds ask nothing (the system's
// question would cover the UI tests' screens).

#if os(iOS)
import UIKit
import UserNotifications

@MainActor
enum HearthPush {
    /// The device's token (hex), once the system has given it.
    private static var token: String?
    /// Gives a token to the signed-in Hearth.
    private static var register: ((String) -> Void)?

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
