// The bell's model over a core in memory: the device's list at once,
// changes made here (read, delete, clear all) shown in the same frame and
// handed to the core, Hearth's list followed when the core says it
// changed, and after every change the icon's badge set and what the
// phone shows of read or gone notifications withdrawn.

import Foundation
import HearthCore
import Testing
@testable import HearthKit

/// The phone behind the bell, in memory: the badge's values in order,
/// what it shows, what was withdrawn.
final class FakePhone: BellSystem, @unchecked Sendable {
    @Locked var badges: [UInt32] = []
    @Locked var showing: [Int64] = []
    /// The person allows the app's notifications.
    @Locked var allowed = true
    @Locked var withdrawn: [Int64] = []

    func setBadge(_ count: UInt32) async { badges.append(count) }
    func shown() async -> [ShownNotification]? { !allowed ? nil : showing.map { ShownNotification(id: $0, atMs: 0) } }
    func withdraw(_ ids: [Int64]) async {
        withdrawn.append(contentsOf: ids)
        showing.removeAll { ids.contains($0) }
    }
}

@MainActor
struct NotificationsModelTests {
    let core = FakeCore()
    let phone = FakePhone()

    func note(_ id: Int64, read: Bool = false) -> AppNotification {
        AppNotification(id: id, kind: "share", subject: "Shared \(id)", link: "/files/all", createdAt: "2026-12-07T10:00:00Z", read: read)
    }

    /// Waits for the model's follow of a change (it runs behind).
    func until(_ what: String, _ check: @MainActor () -> Bool) async {
        for _ in 0..<400 where !check() { try? await Task.sleep(for: .milliseconds(5)) }
        #expect(check(), "\(what)")
    }

    @Test func theDevicesListAtOnceAndTheMarks() async {
        core.bellItems = [note(3), note(2), note(1, read: true)]
        let bell = NotificationsModel(core: core, system: phone)
        // From the device, before anything is asked of Hearth.
        #expect(bell.items.map(\.id) == [3, 2, 1] && bell.unread == 2)
        #expect(!core.calls.contains("bell refresh"))
        bell.markRead(3)
        #expect(bell.unread == 1 && bell.items.first?.read == true, "shown in the same frame")
        bell.markAllRead()
        #expect(bell.unread == 0)
        #expect(core.calls.suffix(2) == ["read 3", "read all"])
        await until("the icon's number follows") { phone.badges.last == 0 }
    }

    @Test func deleteOneAndClearAll() async {
        core.bellItems = [note(3), note(2), note(1)]
        phone.showing = [3, 2, 1]
        let bell = NotificationsModel(core: core, system: phone)
        bell.delete(2)
        #expect(bell.items.map(\.id) == [3, 1] && bell.unread == 2, "gone in the same frame")
        // What the phone showed of it goes too; the others stay.
        await until("the deleted one's notification is withdrawn") { phone.withdrawn == [2] && phone.badges.last == 2 }
        #expect(phone.showing == [3, 1])
        bell.clearAll()
        #expect(bell.items.isEmpty && bell.unread == 0)
        await until("every notification is withdrawn") { phone.showing.isEmpty && phone.badges.last == 0 }
        #expect(core.calls.filter { $0 == "delete 2" || $0 == "clear" } == ["delete 2", "clear"])
    }

    /// Deleted and read on the web: the next read of Hearth's list (the
    /// bell opened, Hearth's silent push) takes them, nothing stays
    /// because the device once had it, and the phone's own notifications
    /// of them are withdrawn.
    @Test func hearthsListReplacesTheDevices() async {
        core.bellItems = [note(3), note(2), note(1)]
        phone.showing = [3, 2, 1]
        let bell = NotificationsModel(core: core, system: phone)
        core.bellOnHearth = [note(3), note(1, read: true)]
        #expect(await bell.refresh())
        #expect(bell.items.map(\.id) == [3, 1] && bell.unread == 1)
        #expect(phone.badges.last == 1)
        #expect(phone.withdrawn.sorted() == [1, 2] && phone.showing == [3], "the deleted and the read one are off the phone")
    }

    /// Dismissed on the phone: iOS tells of one, which is read on Hearth
    /// before the app rests again; a stack cleared at once is found at the
    /// next look. Neither is deleted.
    @Test func whatIsClearedFromThePhoneIsRead() async {
        core.bellItems = [note(3), note(2), note(1)]
        phone.showing = [3, 2, 1]
        let bell = NotificationsModel(core: core, system: phone)
        await bell.refresh()
        phone.showing = [2, 1]
        await bell.dismissed(3)
        #expect(core.calls.contains("read 3") && core.calls.last == "bell refresh", "sent before it returns")
        #expect(bell.unread == 2)
        phone.showing = []
        await bell.refresh()
        await until("the cleared stack is read") { bell.unread == 0 && phone.badges.last == 0 }
        #expect(bell.items.map(\.id) == [3, 2, 1], "read, not deleted")
    }

    /// Notifications switched off for the app: what the phone no longer
    /// shows was not cleared by the person.
    @Test func notificationsSwitchedOffReadNothing() async {
        core.bellItems = [note(2), note(1)]
        phone.showing = [2, 1]
        let bell = NotificationsModel(core: core, system: phone)
        await bell.refresh()
        phone.allowed = false
        phone.showing = []
        await bell.refresh()
        phone.allowed = true
        await bell.refresh()
        #expect(bell.unread == 2)
    }

    /// Left at once after a change: it is sent while the app still runs;
    /// with nothing waiting, nothing is asked.
    @Test func leavingSendsWhatWaits() async {
        let bell = NotificationsModel(core: core, system: phone)
        await bell.sendWaiting()
        #expect(!core.calls.contains("bell refresh"))
        core.bellWaits = 1
        await bell.sendWaiting()
        #expect(core.calls.contains("bell refresh"))
    }

    /// In front, the core runs with Hearth; behind, it is stopped; in
    /// front again, it runs again (and so reads Hearth's list again).
    @Test func inFrontTheCoreRunsAndBehindItStops() async {
        core.bellItems = [note(2), note(1)]
        let bell = NotificationsModel(core: core, system: phone)
        bell.resume()
        bell.resume()
        await until("the run started once") { core.calls.filter { $0 == "bell run" }.count == 1 }
        bell.pause()
        #expect(core.calls.last == "bell stop")
        core.bellOnHearth = [note(1)]
        bell.resume()
        await until("Hearth's list at the next open") { bell.items.map(\.id) == [1] }
        #expect(core.calls.filter { $0 == "bell run" }.count == 2)
    }

    @Test func offlineKeepsTheListAndARefusalIsSaid() async {
        core.bellItems = [note(2), note(1)]
        let bell = NotificationsModel(core: core, system: phone)
        core.bellRefreshError = .Offline
        #expect(await bell.refresh() == false)
        #expect(bell.items.map(\.id) == [2, 1] && bell.failure == nil)
        // Offline a delete still shows (the core queues it).
        bell.delete(2)
        #expect(bell.items.map(\.id) == [1])
        core.bellRefreshError = .Refused(status: 500, code: "error", message: "Try again")
        #expect(await bell.refresh() == false)
        #expect(bell.failure == "Try again")
        core.bellRefreshError = nil
        #expect(await bell.refresh())
        #expect(bell.failure == nil)
    }

    /// A start with a kept session has its bell at once, and it stays
    /// through the check with Hearth (which reports no new sign-in for
    /// the same account): found by the live walk, where Home had no bell
    /// after every start but the first.
    @Test func aKeptSessionStartsWithItsBell() async {
        core.kept = account(7)
        core.bellItems = [note(2), note(1)]
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        // Set after the model is made, as the app sets it at start.
        app.bellSystem = phone
        #expect(app.bell != nil, "the bell at the first frame")
        #expect(app.bell?.unread == 2, "the device's list at the first frame")
        // The check with Hearth answers the same account: no new sign-in.
        core.restored = Restored(account: account(7), offline: false)
        await app.session.restore()
        #expect(app.bell != nil, "the bell after the check with Hearth")
        await app.bell?.refresh()
        #expect(app.bell?.unread == 2 && phone.badges.last == 2)
        await app.signOut()
        #expect(app.bell == nil)
    }
}
