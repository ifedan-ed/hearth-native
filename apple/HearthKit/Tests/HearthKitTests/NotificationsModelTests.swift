// The bell's model over a core in memory: the list, its marks, and the
// icon's badge following the unread count.

import HearthCore
import Testing
@testable import HearthKit

@MainActor
struct NotificationsModelTests {
    let core = FakeCore()

    func note(_ id: Int64, read: Bool = false) -> AppNotification {
        AppNotification(id: id, kind: "share", subject: "Shared \(id)", link: "/files/all", createdAt: "2026-12-07T10:00:00Z", read: read)
    }

    @Test func theListAndTheBadgeFollowTheMarks() async {
        core.bellItems = [note(3), note(2), note(1, read: true)]
        var badges: [UInt32] = []
        let bell = NotificationsModel(core: core) { badges.append($0) }
        await bell.load()
        #expect(bell.items.map(\.id) == [3, 2, 1] && bell.unread == 2)
        await bell.markRead(3)
        #expect(bell.unread == 1 && bell.items.first?.read == true)
        await bell.markAllRead()
        #expect(bell.unread == 0)
        #expect(core.calls.suffix(2) == ["read 3", "read all"])
        #expect(badges == [2, 1, 0], "the icon's number after each read of the list")
    }

    /// A start with a kept session has its bell at once, and it stays
    /// through the check with Hearth (which reports no new sign-in for
    /// the same account): found by the live walk, where Home had no bell
    /// after every start but the first.
    @Test func aKeptSessionStartsWithItsBell() async {
        core.kept = account(7)
        core.bellItems = [note(2), note(1)]
        var badges: [UInt32] = []
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        app.setBadge = { badges.append($0) }
        #expect(app.bell != nil, "the bell at the first frame")
        // The check with Hearth answers the same account: no new sign-in.
        core.restored = Restored(account: account(7), offline: false)
        await app.session.restore()
        #expect(app.bell != nil, "the bell after the check with Hearth")
        await app.bell?.load()
        #expect(app.bell?.unread == 2 && badges.last == 2)
        await app.signOut()
        #expect(app.bell == nil)
    }
}
