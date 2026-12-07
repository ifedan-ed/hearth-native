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
}
