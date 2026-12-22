// The system's side of Hearth's notifications (HearthKit's BellSystem):
// the app icon's badge, and the notifications the system shows (the lock
// screen and Notification Centre), which Hearth's pushes put there and
// only the app can take away. One read or deleted on the web or another
// device stayed there until tapped; now the bell's model asks, after
// every change it hears of, which of them are read or gone, and those
// are removed here. Each is known by Hearth's id, which the push carries
// beside its text (the payload's "id").

import Foundation
import HearthCore
import HearthKit
import UserNotifications

struct PhoneBell: BellSystem {
    func setBadge(_ count: UInt32) async {
        try? await UNUserNotificationCenter.current().setBadgeCount(Int(count))
    }

    func shown() async -> [ShownNotification]? {
        // Switched off, the system shows none and forgets those it had:
        // not the person clearing them.
        guard await UNUserNotificationCenter.current().notificationSettings().notificationCenterSetting == .enabled else { return nil }
        return await Self.delivered().map { ShownNotification(id: $0.id, atMs: $0.atMs) }
    }

    func withdraw(_ ids: [Int64]) async {
        let gone = await Self.delivered().filter { ids.contains($0.id) }.map(\.identifier)
        guard !gone.isEmpty else { return }
        UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: gone)
    }

    /// One of Hearth's notifications as the system shows it.
    private struct Delivered: Sendable {
        /// The system's name for it (what it is removed by).
        let identifier: String
        /// Hearth's id.
        let id: Int64
        /// When the system showed it, Unix milliseconds.
        let atMs: Int64
    }

    /// Hearth's notifications the system shows now (a push with no id,
    /// such as Settings' test notification, is not one of the bell's).
    /// Read inside the system's callback, so nothing of the system's own
    /// objects leaves it.
    private static func delivered() async -> [Delivered] {
        await withCheckedContinuation { done in
            UNUserNotificationCenter.current().getDeliveredNotifications { notes in
                done.resume(returning: notes.compactMap { note in
                    guard let id = (note.request.content.userInfo["id"] as? NSNumber)?.int64Value else { return nil }
                    return Delivered(identifier: note.request.identifier, id: id,
                                     atMs: Int64(note.date.timeIntervalSince1970 * 1000))
                })
            }
        }
    }
}
