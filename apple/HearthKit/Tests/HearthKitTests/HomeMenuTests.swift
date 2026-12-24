// The menu of the apps' icons held on the Home Screen: what each item
// opens, which file and chats are in it, and that nothing of an account
// is left there after its session.

import Foundation
import HearthCore
import Testing
@testable import HearthKit
@testable import TalkKit

/// The fixed items' types an app's Info.plist lists, in its order.
private func fixedItems(_ app: String) throws -> [String] {
    let apple = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()
    let data = try Data(contentsOf: apple.appendingPathComponent("\(app)/Info.plist"))
    let plist = try PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any]
    let items = plist?["UIApplicationShortcutItems"] as? [[String: Any]] ?? []
    return items.compactMap { $0["UIApplicationShortcutItemType"] as? String }
}

private func listed(_ path: String, dir: Bool = false) -> ListEntry {
    ListEntry(entry: entry(path, dir: dir), owner: "", role: "", shareId: 0, atMs: 0)
}

@MainActor
struct HomeMenuTests {
    /// What the system was given, each time.
    private final class Given {
        var all: [[HomeMenuItem]] = []
    }

    private func wait(_ done: () -> Bool) async {
        for _ in 0..<500 where !done() { try? await Task.sleep(for: .milliseconds(10)) }
    }

    @Test func infoPlistsItemsAllLeadSomewhere() throws {
        #expect(try fixedItems("Hearth") == [HomeMenu.uploadFiles, HomeMenu.uploadPhotos, HomeMenu.scan])
        #expect(HomeMenu.route(HomeMenuItem(type: HomeMenu.uploadFiles)) == .upload(photos: false))
        #expect(HomeMenu.route(HomeMenuItem(type: HomeMenu.uploadPhotos)) == .upload(photos: true))
        #expect(HomeMenu.route(HomeMenuItem(type: HomeMenu.scan)) == .scan)
        #expect(HomeMenu.route(HomeMenuItem(type: HomeMenu.openFile)) == nil)
        #expect(HomeMenu.route(HomeMenuItem(type: "else", value: "/a.txt")) == nil)
    }

    @Test func theNewestFileIsTheOneItemAdded() {
        let core = FakeCore()
        core.lists[.recent] = [listed("/Folder", dir: true), listed("/Docs/a.pdf"), listed("/b.txt")]
        let items = HomeMenu.items(core: core)
        #expect(items == [HomeMenuItem(type: HomeMenu.openFile, title: "a.pdf", icon: "ic_file", value: "/Docs/a.pdf")])
        #expect(items.first.flatMap(HomeMenu.route) == .file("/Docs/a.pdf"))
        core.signedOutLists = true
        #expect(HomeMenu.items(core: core).isEmpty)
    }

    @Test func itFollowsTheListAndIsGivenOnlyWhenItChanges() async {
        let core = FakeCore()
        core.lists[.recent] = [listed("/a.txt")]
        let given = Given()
        let menu = HomeMenuFollower(core: core, settle: .milliseconds(10)) { given.all.append($0) }
        menu.changed()
        await wait { given.all.count == 1 }
        #expect(given.all.last?.map(\.value) == ["/a.txt"])
        menu.changed()
        try? await Task.sleep(for: .milliseconds(150))
        #expect(given.all.count == 1)
        core.lists[.recent] = [listed("/b.txt"), listed("/a.txt")]
        menu.changed()
        await wait { given.all.count == 2 }
        #expect(given.all.last?.map(\.value) == ["/b.txt"])
    }

    @Test func signedOutNothingIsLeftNorComesBack() async {
        let core = FakeCore()
        core.lists[.recent] = [listed("/a.txt")]
        let given = Given()
        let menu = HomeMenuFollower(core: core, settle: .milliseconds(20)) { given.all.append($0) }
        // The app has just started signed out: what an earlier session
        // left goes, though this one gave nothing.
        menu.clear()
        #expect(given.all == [[]])
        // A change still settling as the session ends gives nothing after it.
        menu.changed()
        menu.clear()
        try? await Task.sleep(for: .milliseconds(200))
        #expect(given.all == [[]])
    }

    @Test func aPickThatStartsTheAppIsHeldUntilItFollows() {
        let picked = Pending<HomeMenuItem>()
        var seen: [String] = []
        picked.asked(HomeMenuItem(type: HomeMenu.scan))
        picked.follow = { seen.append($0.type) }
        picked.asked(HomeMenuItem(type: HomeMenu.uploadFiles))
        #expect(seen == [HomeMenu.scan, HomeMenu.uploadFiles])
        picked.follow = { seen.append($0.type) }
        #expect(seen.count == 2)
    }
}

@MainActor
struct TalkHomeMenuTests {
    private func app(_ core: FakeCore, _ talk: FakeTalk, _ events: CoreEvents = CoreEvents()) -> TalkAppModel {
        TalkAppModel(core: core, coreEvents: events.stream) { _ in (talk, talk.events) }
    }

    @Test func newChatIsInInfoPlist() throws {
        #expect(try fixedItems("Talk") == [TalkHomeMenu.newChat])
        #expect(TalkHomeMenu.ask(HomeMenuItem(type: TalkHomeMenu.newChat)) == .newChat)
        #expect(TalkHomeMenu.ask(HomeMenuItem(type: "else")) == nil)
    }

    @Test func theThreeNewestChatsByNameAlone() throws {
        let newest = TalkHomeMenu.newest(try samples().rooms().shuffled())
        #expect(newest.map(\.name) == ["Family", "Ada Okafor", "Design team"])
        let items = TalkHomeMenu.items(newest, namesShown: true)
        #expect(items.map(\.title) == ["Family", "Ada Okafor", "Design team"])
        #expect(items.compactMap(TalkHomeMenu.ask) == newest.map { .chat($0.id) })
        // Notifications say nothing on this phone: nor does the menu.
        #expect(TalkHomeMenu.items(newest, namesShown: false).isEmpty)
    }

    @Test func theyGoWithTheSession() async {
        let core = FakeCore()
        core.kept = account()
        core.restored = Restored(account: account(), offline: false)
        let events = CoreEvents()
        let model = app(core, samples(), events)
        #expect(model.newestChats.count == 3)
        var told: [Int] = []
        model.onNewestChats = { told.append($0.count) }
        model.asksNewChat = true
        let run = Task { await model.run() }
        defer { run.cancel() }
        events.signedOut()
        await observed { model.session.account == nil }
        #expect(told.last == 0 && model.newestChats.isEmpty && !model.asksNewChat)
    }
}
