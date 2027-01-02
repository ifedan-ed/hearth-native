// Who sends the transfers, by the app's state: while the app is in front
// the core sends them itself (fast, in process, resumed with ranges);
// when it goes to the background, what is left is handed to the
// background URLSession, which goes on with the app suspended or closed.
// A background refresh (BGAppRefreshTask) catches up and hands out more.

import Foundation
import HearthCore
import HearthKit
import os
#if os(iOS)
import BackgroundTasks
import UIKit
import UserNotifications
#endif

@MainActor
final class TransferRunner {
    /// The one per process (the app delegate's wake-ups reach it here).
    static var shared: TransferRunner?
    static let refreshTask = "com.danvics.hearth.refresh"

    let core: any HearthProtocol
    let pump: StepPump
    let session: BackgroundTransfers
    /// The share extension's session, for the answers to what it started
    /// (the sheet is gone by then); its pump hands out the rest.
    let shareSession: BackgroundTransfers
    /// The pump of the share extension's session's answers in this process.
    let sharePump: StepPump
    private var loop: Task<Void, Never>?
    private let log = Logger(subsystem: "com.danvics.hearth", category: "transfers")
    /// Test builds: every transfer through the background session
    /// (HEARTH_TEST_TRANSFERS=background, for its budget; stall-once, whose
    /// first upload task the session never starts: testStalledUploadRecovers).
    let backgroundOnly: Bool

    init(core: any HearthProtocol, group: String?) {
        self.core = core
        session = BackgroundTransfers.named(BackgroundTransfers.appSession)
        pump = StepPump(core: core, sender: session)
        session.attach(pump)
        shareSession = BackgroundTransfers.named(BackgroundTransfers.shareSession, group: group)
        sharePump = StepPump(core: core, sender: shareSession)
        shareSession.attach(sharePump)
        #if HEARTH_TEST_SEAMS
        backgroundOnly = ["background", "stall-once"].contains(ProcessInfo.processInfo.environment["HEARTH_TEST_TRANSFERS"] ?? "")
        #else
        backgroundOnly = false
        #endif
    }

    /// Signed in and the app in front (at launch too): steps the sessions
    /// lost or have not started go back to the core (StepPump.reconcile:
    /// an upload handed over while the app was behind is never left at
    /// nought waiting for the system), then the core sends until there
    /// is nothing left, looking again every few seconds (a new upload,
    /// the network back).
    func foreground() {
        guard loop == nil else { return }
        // In front the core sends (StepPump.setInFront); the test mode
        // that sends everything through the session keeps handing out.
        pump.setInFront(!backgroundOnly)
        sharePump.setInFront(!backgroundOnly)
        loop = Task { [core, pump, shareSession, backgroundOnly, log] in
            await pump.withdraw(alongside: [shareSession])
            await pump.reconcile(alongside: [shareSession])
            // A catch-up (changes made offline sent, kept folders checked)
            // at the start, after Hearth was out of reach, and every few
            // minutes; transfers alone in between.
            var catchUpAt = ContinuousClock.now
            while !Task.isCancelled {
                if backgroundOnly {
                    await pump.pump()
                    try? await Task.sleep(for: .milliseconds(200))
                    continue
                }
                do {
                    let catchingUp = ContinuousClock.now >= catchUpAt
                    let r: TransfersRun
                    if catchingUp {
                        r = try await core.catchUp(budgetMs: 15_000)
                    } else {
                        r = try await core.runTransfers(budgetMs: 15_000, only: nil)
                    }
                    if catchingUp || r.offline {
                        // Out of reach: catch up again as soon as Hearth may be back.
                        catchUpAt = ContinuousClock.now + .seconds(r.offline ? 15 : 300)
                    }
                    if r.more { continue }
                    try? await Task.sleep(for: .seconds(r.offline ? 15 : 2))
                } catch {
                    log.error("transfers: \(CoreErrors.message(error), privacy: .public)")
                    try? await Task.sleep(for: .seconds(15))
                }
            }
        }
    }

    /// The app leaves the front: the core's current step finishes (within
    /// the time the system gives), then what is left goes to the session.
    func background() {
        loop?.cancel()
        loop = nil
        pump.setInFront(false)
        sharePump.setInFront(false)
        #if os(iOS)
        let id = UIApplication.shared.beginBackgroundTask(withName: "transfers")
        Task { [pump] in
            // A run stops after its step in flight; the leases it held are
            // let go, and the pump finds the transfers free.
            try? await Task.sleep(for: .seconds(1))
            await pump.pump()
            UIApplication.shared.endBackgroundTask(id)
        }
        #else
        Task { [pump] in await pump.pump() }
        #endif
    }

    /// The person stopped a transfer: the sessions' tasks still sending
    /// it end now.
    func withdraw() {
        Task { [pump, shareSession] in await pump.withdraw(alongside: [shareSession]) }
    }

    /// Signed out: nothing more is sent.
    func stop() {
        loop?.cancel()
        loop = nil
        pump.setInFront(false)
        sharePump.setInFront(false)
    }

    #if os(iOS)
    /// Registered once at launch, before the app finishes launching.
    static func registerRefresh() {
        BGTaskScheduler.shared.register(forTaskWithIdentifier: refreshTask, using: nil) { task in
            guard let refresh = task as? BGAppRefreshTask else { return }
            // The system's task object, used only on the main actor below.
            nonisolated(unsafe) let task = refresh
            Task { @MainActor in
                schedule()
                guard let runner = shared else { task.setTaskCompleted(success: false); return }
                let work = Task {
                    _ = try? await runner.core.catchUp(budgetMs: 20_000)
                    await runner.pump.pump()
                }
                task.expirationHandler = { work.cancel() }
                await work.value
                task.setTaskCompleted(success: true)
            }
        }
    }

    /// Asks for the next background refresh (the system picks the time).
    static func schedule() {
        let r = BGAppRefreshTaskRequest(identifier: refreshTask)
        r.earliestBeginDate = Date(timeIntervalSinceNow: 30 * 60)
        try? BGTaskScheduler.shared.submit(r)
    }
    #endif

    /// The system woke the app for a session's events: its own, or the
    /// share extension's.
    func woke(session identifier: String, done: @escaping () -> Void) {
        if identifier == BackgroundTransfers.shareSession {
            shareSession.wokeForEvents(done)
        } else {
            session.wokeForEvents(done)
        }
    }
}

#if os(iOS)
/// UIKit's calls that SwiftUI has no form of: the background session's
/// wake-up, the background refresh's registration at launch, the
/// device's push token, Hearth's silent push, a notification of Hearth's
/// dismissed or tapped, and the window's scene (HomeScreenMenu).
@MainActor
final class AppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        TransferRunner.registerRefresh()
        UNUserNotificationCenter.current().delegate = self
        HearthPush.registerCategory()
        #if HEARTH_TEST_SEAMS
        if let link = LaunchSettings.testNotification { Task { await HearthPush.showTestNotification(link: link) } }
        #endif
        return true
    }

    /// The window's scene hears of a pick in the Home Screen's menu.
    func application(_ application: UIApplication, configurationForConnecting connectingSceneSession: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        HomeScreenMenu.scene(for: connectingSceneSession, options: options)
    }

    /// One of Hearth's was dismissed (read on Hearth) or tapped (its place
    /// opens). One of another account's is nothing to this one.
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let info = response.notification.request.content.userInfo
        guard !PushAccount.isAnothers(info) else { return }
        switch response.actionIdentifier {
        case UNNotificationDismissActionIdentifier:
            guard let id = (info["id"] as? NSNumber)?.int64Value else { return }
            await HearthPush.dismissed?(id)
        case UNNotificationDefaultActionIdentifier:
            guard let link = info["link"] as? String else { return }
            await HearthPush.taps.tapped(link)
        default:
            break
        }
    }

    func application(_ application: UIApplication, handleEventsForBackgroundURLSession identifier: String,
                     completionHandler: @escaping () -> Void) {
        TransferRunner.shared?.woke(session: identifier, done: completionHandler)
    }

    /// The device's APNs token for Hearth's notifications (HearthPush).
    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        HearthPush.received(deviceToken)
    }

    /// Hearth's silent push (notifications read or removed elsewhere):
    /// the bell follows, and what the phone shows of them is withdrawn
    /// (HearthPush.woke).
    func application(_ application: UIApplication,
                     didReceiveRemoteNotification userInfo: [AnyHashable: Any]) async -> UIBackgroundFetchResult {
        await HearthPush.woke()
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: any Error) {
        Diagnostics.record("push", "register", error)
    }
}
#endif
