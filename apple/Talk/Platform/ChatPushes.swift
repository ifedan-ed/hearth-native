// Talk's notifications of new messages (Hearth's internal/push chat.go):
// Hearth pushes them straight to APNs on Talk's own topic as alerts, one
// per chat (the chat is the thread and the collapse id, so iOS groups and
// replaces them), naming the chat and who wrote, never the words. iOS
// shows them itself, closed app or not; the phone's Focus decides whether
// they sound. Here: the alert token goes to Hearth (kind chat, beside the
// VoIP token of calls), a tap opens the chat, the chat on the screen gets
// no banner, and a chat read anywhere loses its notifications (Hearth's
// background push of the reading, the chat opened here, or its unread
// gone while Talk runs). The share extension's notification that a share
// waits for its chat comes here too.

import HearthCore
import ShareKit
import TalkKit
import UIKit
import UserNotifications
import os

/// The notification side of Talk's app: UIKit's delegate for the alert
/// token and background pushes, and the notification centre's for taps
/// and banners in front.
@MainActor
final class ChatPushes: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    /// The app model, once started (TalkStartup sets it; UIKit makes this
    /// delegate before SwiftUI's app starts it).
    static weak var app: TalkAppModel?
    nonisolated private static let log = Logger(subsystem: "com.danvics.hearth.talk", category: "chats")

    /// A chat's thread, as Hearth names it.
    static func thread(_ room: Int64) -> String { "talk-\(room)" }

    func application(_ application: UIApplication, didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        application.registerForRemoteNotifications()
        return true
    }

    /// Upright on an iPhone, turning on the open iPhone Duo and on iPad.
    func application(_ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask {
        OpenScreen.ways(for: window)
    }

    /// The window's scene hears of a pick in the Home Screen's menu.
    func application(_ application: UIApplication, configurationForConnecting connectingSceneSession: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        HomeScreenMenu.scene(for: connectingSceneSession, options: options)
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        let hex = deviceToken.map { String(format: "%02x", $0) }.joined()
        Self.log.notice("alert token for messages")
        Task { await Self.app?.received(chatToken: hex, environment: VoipPush.environment) }
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        Self.log.error("no alert token: \(error.localizedDescription, privacy: .public)")
    }

    /// A background push: Hearth's word that a chat was read elsewhere.
    func application(_ application: UIApplication, didReceiveRemoteNotification userInfo: [AnyHashable: Any]) async -> UIBackgroundFetchResult {
        guard let push = Self.read(userInfo), push.read else { return .noData }
        await Self.clear(room: push.roomId)
        return .newData
    }

    /// A call nobody answered: a notification of its own beside the phone's
    /// Recents, which says nothing by itself. It is the chat's, so it goes
    /// when the chat is read, and a tap opens the chat.
    static func missed(room: Int64, name: String) {
        guard app?.chat?.roomId != room || UIApplication.shared.applicationState != .active else { return }
        let content = UNMutableNotificationContent()
        content.title = name
        content.body = "Missed call"
        content.sound = .default
        content.threadIdentifier = thread(room)
        content.userInfo = [missedRoom: room]
        UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: "missed-\(UUID().uuidString)", content: content, trigger: nil))
    }

    /// The chat of a missed call's notification.
    nonisolated private static let missedRoom = "missedRoom"

    /// Takes a chat's delivered notifications away.
    static func clear(room: Int64) async {
        let centre = UNUserNotificationCenter.current()
        let ids = await centre.deliveredNotifications().filter { $0.request.content.threadIdentifier == thread(room) }.map(\.request.identifier)
        if !ids.isEmpty { centre.removeDeliveredNotifications(withIdentifiers: ids) }
    }

    /// Takes away the notifications of shares waiting for a chat (Talk is in
    /// front, where Send to asks for it).
    static func clearShares() {
        let centre = UNUserNotificationCenter.current()
        Task {
            let ids = await centre.deliveredNotifications().filter { $0.request.content.threadIdentifier == ShareBox.thread }.map(\.request.identifier)
            if !ids.isEmpty { centre.removeDeliveredNotifications(withIdentifiers: ids) }
        }
    }

    /// Takes away the notifications of chats with nothing unread (read on
    /// another device while Talk runs, or here).
    static func tidy() {
        guard let list = app?.list else { return }
        let read = Set((list.pinned + list.rows).filter { $0.chat.unread == 0 }.map { thread($0.id) })
        Task {
            let centre = UNUserNotificationCenter.current()
            let ids = await centre.deliveredNotifications().filter { read.contains($0.request.content.threadIdentifier) }.map(\.request.identifier)
            if !ids.isEmpty { centre.removeDeliveredNotifications(withIdentifiers: ids) }
        }
    }

    /// A push's payload, read by the core (nil: no chat push, or another
    /// account's).
    nonisolated static func read(_ userInfo: [AnyHashable: Any]) -> ChatPush? {
        guard !PushAccount.isAnothers(userInfo), let data = try? JSONSerialization.data(withJSONObject: userInfo) else { return nil }
        return chatPush(payload: String(decoding: data, as: UTF8.self))
    }

    /// In front: a chat's banner shows unless that chat is on the screen,
    /// or the push is another account's; a share's never, as Send to opens
    /// instead.
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions {
        if notification.request.content.threadIdentifier == ShareBox.thread {
            await MainActor.run { Self.app?.shares.look() }
            return []
        }
        let info = notification.request.content.userInfo
        guard !PushAccount.isAnothers(info) else { return [] }
        guard let push = Self.read(info) else { return [.banner, .list, .sound] }
        let onScreen = await MainActor.run { Self.app?.chat?.roomId == push.roomId }
        return onScreen ? [] : [.banner, .list, .sound]
    }

    /// A tap: its chat opens. (A share's has none: Talk looks for shares
    /// whenever it comes to the front.)
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let info = response.notification.request.content.userInfo
        guard let room = (info[Self.missedRoom] as? NSNumber)?.int64Value ?? Self.read(info)?.roomId else { return }
        await MainActor.run { Self.app?.askedChat = room }
    }
}
