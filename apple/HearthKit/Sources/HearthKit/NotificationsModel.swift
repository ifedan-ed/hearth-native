// Hearth's notifications in the app (Maintainer, 2026-12-07: "no way to clear
// Hearth's notifications"): the web bell's list, opened from the bar, each
// one opened by a tap, marked read by a swipe, or all at once. The unread
// count is the app icon's badge, set whenever it changes here.

import Foundation
import HearthCore
import Observation

@MainActor
@Observable
public final class NotificationsModel {
    /// Newest first, as Hearth lists them.
    public private(set) var items: [AppNotification] = []
    /// How many are unread (the bell's mark and the icon's badge).
    public private(set) var unread: UInt32 = 0
    /// Hearth refused, in its words; nil otherwise (offline keeps the list).
    public private(set) var failure: String?

    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let badge: @MainActor (UInt32) async -> Void

    /// `badge` sets the app icon's number (the system's, in the app).
    public init(core: any HearthProtocol, badge: @escaping @MainActor (UInt32) async -> Void) {
        self.core = core
        self.badge = badge
    }

    /// Asks Hearth for the list and the count; the badge follows.
    public func load() async {
        do {
            let page = try await core.notifications()
            items = page.items
            unread = page.unread
            failure = nil
            await badge(unread)
        } catch CoreError.Offline {
            return
        } catch {
            failure = CoreErrors.message(error)
        }
    }

    /// Marks one read (a swipe, or a tap that opens it), then reads the
    /// list again.
    public func markRead(_ id: Int64) async {
        await mark(id)
    }

    /// Marks every one read.
    public func markAllRead() async {
        await mark(nil)
    }

    private func mark(_ id: Int64?) async {
        do {
            try await core.markNotificationsRead(id: id)
        } catch CoreError.Offline {
            return
        } catch {
            failure = CoreErrors.message(error)
            return
        }
        await load()
    }
}
