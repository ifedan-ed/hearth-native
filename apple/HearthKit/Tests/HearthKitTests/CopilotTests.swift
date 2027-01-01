// The Copilot's measurements as the logs carry them (ci/apple reads them).

import Foundation
import HearthCore
import Testing
@testable import HearthKit

struct CopilotTests {
    @Test func budgetLinesNameOnlyWhatWasMeasured() {
        #expect(BudgetMeasurement.copilotList(chats: 200, .milliseconds(3)).line == "budget copilot-list chats=200 ms=3.0")
        #expect(BudgetMeasurement.copilotUpdate(.microseconds(1500)).line == "budget copilot-update ms=1.5")
    }

    @MainActor @Test func theDefaultsBeforeTheDeviceHasSettings() {
        #expect(CopilotModel.noPrefs.steps == .summary)
        #expect(!CopilotModel.noPrefs.available)
        #expect(CopilotModel.noPrefs.models.isEmpty)
    }
}

/// Run a second action while the first request is still in flight.
/// Only that first request takes the action, with no sleeps or server.
private final class CopilotReads: Copilot, @unchecked Sendable {
    @MainActor var beforeReply: (@MainActor () async throws -> Void)?
    @Locked var removed: [Int64] = []
    @Locked var uploads: [String] = []
    @Locked var history: [CopilotChat] = []

    @MainActor private func reply() async throws {
        let action = beforeReply
        beforeReply = nil
        try await action?()
    }

    override func prefs() throws -> CopilotPrefs { throw CoreError.Offline }
    override func folders() -> [CopilotFolder] { [] }
    override func chats(limit: UInt32, offset: UInt32) -> [CopilotChat] { history }
    override func thread(id: Int64) -> CopilotThread? { nil }
    override func watch() throws -> CopilotWatch { throw CoreError.Offline }
    override func send(chat: Int64, q: CopilotQuestion) async throws -> CopilotRun {
        try await reply()
        throw CoreError.Internal(message: "Question refused")
    }
    override func attach(file: Int64) async throws -> CopilotAttachment {
        try await reply()
        return CopilotAttachment(id: file, name: "Report", kind: "document")
    }
    override func upload(path: String, name: String, mime: String) async throws -> CopilotAttachment {
        uploads.append(name)
        try await reply()
        return CopilotAttachment(id: 20, name: name, kind: "picture")
    }
    override func unattach(id: Int64) async { removed.append(id) }
    override func refreshChats() async throws -> Bool {
        let before = history
        try await reply()
        return before != history
    }
    override func refreshPrefs() async -> CopilotPrefs { await CopilotModel.noPrefs }
    override func refreshFolders() async -> [CopilotFolder] { [] }
    override func refreshThread(id: Int64) async throws -> CopilotThread {
        try await reply()
        return CopilotThread(id: id, title: "Chat \(id)", turns: [], more: true, busy: false)
    }
    override func older(id: Int64) async throws -> CopilotThread {
        try await reply()
        return CopilotThread(id: id, title: "Older page", turns: [], more: false, busy: false)
    }
    override func show(chat: Int64, message: Int64, run: Int64) async throws -> CopilotThread {
        try await reply()
        return CopilotThread(id: chat, title: "Earlier version", turns: [], more: false, busy: false)
    }
}

@MainActor
struct CopilotReadTests {
    @Test func onlyAnAcceptedQuestionClearsTheField() {
        let model = CopilotModel(core: CopilotReads(noHandle: .init()))
        model.newChat()
        model.uploading = ["photo.jpg"]
        #expect(!model.canSend("Question"))
        #expect(!model.send("Question"))
        #expect(!model.writing)
        model.uploading = []
        model.model = "small"
        model.prefs.models = [CopilotModelChoice(name: "small", vision: false)]
        model.attached = [CopilotAttachment(id: 7, name: "photo.jpg", kind: "picture")]
        #expect(!model.canSend("Question"))
        #expect(!model.send("Question"))
        #expect(model.attached.map(\.id) == [7])
        model.writing = true
        #expect(!model.send("Next"))
        #expect(model.queued == nil)
        model.attached = []
        #expect(!model.send("  "))
        #expect(model.canSend("Next"))
        #expect(model.send("Next"))
        #expect(!model.canSend("Keep this"))
        #expect(!model.send("Keep this"))
        #expect(model.queued == "Next")
        model.unqueue()
        #expect(model.recover("") == "Next")
    }

    @Test(.timeLimit(.minutes(1))) func aRefusalKeepsFilesAddedWhileSending() async throws {
        let core = CopilotReads(noHandle: .init())
        let model = CopilotModel(core: core)
        model.newChat()
        await model.attach(7)
        core.beforeReply = { await model.attach(8) }
        #expect(model.send("Compare"))
        #expect(model.send("Next"))
        #expect(model.queued == "Next")
        while model.writing {
            try Task.checkCancellation()
            await Task.yield()
        }
        #expect(model.returned == "Compare")
        #expect(model.attached.map(\.id) == [7, 8])
        #expect(model.notice == "Question refused")
        // A refusal also returns the follow-up. It must never
        // run after some other, later question.
        #expect(model.queued == nil)
        #expect(model.recover("Keep this") == "Compare")
        #expect(model.recover("") == "Next")
        #expect(model.returned == "Keep this")
        model.newChat()
        #expect(model.returned == nil)
        #expect(model.recover("Other") == "Other")
    }

    @Test func aLatePickerCleansUpItsFilesWithoutUploading() async throws {
        let core = CopilotReads(noHandle: .init())
        let model = CopilotModel(core: core)
        await model.open(7)
        let owner = model.composer
        await model.open(7)
        #expect(model.composer == owner)
        await model.open(8)
        await model.open(7)
        #expect(model.composer != owner)
        for scan in [true, false] {
            let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: false)
            defer { try? FileManager.default.removeItem(at: dir) }
            let file = dir.appendingPathComponent("page.jpg")
            try Data().write(to: file)
            if scan { await model.upload(scan: [file], for: owner) }
            else { await model.upload(taken: file, for: owner) }
            #expect(!FileManager.default.fileExists(atPath: dir.path))
        }
        #expect(core.uploads.isEmpty)
        #expect(model.attached.isEmpty)
    }

    /// A picked file that could not be read is said in the chat it was
    /// picked for, and in no other.
    @Test func aPickedFileThatCannotBeReadIsSaid() {
        let model = CopilotModel(core: CopilotReads(noHandle: .init()))
        model.newChat()
        let owner = model.composer
        model.unread(for: owner)
        #expect(model.notice == "This file could not be read")
        model.noticeSeen()
        model.newChat()
        model.unread(for: owner)
        #expect(model.notice == nil)
        #expect(FileWords.unread(1) == "1 item could not be read")
        #expect(FileWords.unread(3) == "3 items could not be read")
    }

    @Test func aLateAttachmentStaysOutOfTheNextQuestion() async throws {
        let core = CopilotReads(noHandle: .init())
        let model = CopilotModel(core: core)
        model.newChat()
        core.beforeReply = {
            model.newChat()
            await model.attach(8)
        }
        await model.attach(7)
        #expect(model.attached.map(\.id) == [8])
        #expect(core.removed == [7])

        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: dir) }
        let pages = ["1.jpg", "2.jpg"].map { dir.appendingPathComponent($0) }
        for page in pages { try Data().write(to: page) }
        core.beforeReply = { model.newChat() }
        await model.upload(scan: pages, name: "Scan")
        #expect(model.uploading.isEmpty)
        #expect(model.attached.isEmpty)
        #expect(core.uploads.count == 1)
        #expect(core.removed == [7, 20])
        #expect(!FileManager.default.fileExists(atPath: dir.path))
    }

    @Test func theListCannotClearAThreadFailure() async {
        let core = CopilotReads(noHandle: .init())
        let model = CopilotModel(core: core)
        core.beforeReply = {
            core.beforeReply = { throw CoreError.Internal(message: "Chat unavailable") }
            await model.open(7)
        }
        await model.refresh()
        #expect(model.notice == "Chat unavailable")
        await model.open(7)
        #expect(model.title == "Chat 7")
        #expect(model.notice == nil)
        model.failed("Read aloud failed")
        await model.refresh()
        #expect(model.notice == "Read aloud failed")
    }

    @Test func anOldFailureCannotUndoARetry() async {
        let core = CopilotReads(noHandle: .init())
        let model = CopilotModel(core: core)
        core.beforeReply = {
            await model.open(7)
            throw CoreError.Internal(message: "Late failure")
        }
        await model.open(7)
        #expect(model.title == "Chat 7")
        #expect(model.notice == nil)
        core.beforeReply = {
            await model.refresh()
            throw CoreError.Offline
        }
        await model.refresh()
        #expect(!model.offline)
    }

    @Test func anOfflineChatCanRetryWithoutLosingItsComposer() async {
        let core = CopilotReads(noHandle: .init())
        let model = CopilotModel(core: core)
        core.beforeReply = { throw CoreError.Offline }
        await model.refresh()
        #expect(model.historyOffline)
        core.beforeReply = { throw CoreError.Offline }
        await model.open(7)
        let owner = model.composer
        await model.attach(9)
        #expect(model.historyOffline && model.threadOffline)
        await model.refresh()
        #expect(!model.historyOffline && model.threadOffline)
        core.beforeReply = {
            await model.retryThread(7)
            throw CoreError.Offline
        }
        await model.retryThread(7)
        #expect(model.title == "Chat 7")
        #expect(!model.offline)
        #expect(model.composer == owner)
        #expect(model.attached.map(\.id) == [9])
        core.beforeReply = { throw CoreError.Offline }
        await model.open(8)
        #expect(model.threadOffline)
        model.newChat()
        await model.retryThread(8)
        #expect(model.chat == 0)
        #expect(!model.offline)
    }

    @Test func aChatRefreshCannotHideAnOfflineListOrAnUnrelatedFailure() async {
        let core = CopilotReads(noHandle: .init())
        let model = CopilotModel(core: core)
        core.beforeReply = { throw CoreError.Offline }
        await model.refresh()
        await model.open(7)
        #expect(model.historyOffline && !model.threadOffline)
        model.say(CoreError.Offline)
        #expect(model.notice == CoreErrors.message(CoreError.Offline))
        await model.refresh()
        #expect(!model.offline)
        #expect(model.notice == CoreErrors.message(CoreError.Offline))
    }

    @Test func aRetrySeesChangesAlreadyKeptByThePreviousRefresh() async {
        let core = CopilotReads(noHandle: .init())
        let model = CopilotModel(core: core)
        core.beforeReply = {
            core.history = [CopilotChat(id: 7, title: "Work", pinned: false, updatedMs: 1, folder: 0, share: "")]
            // The first read updated the cache. The second reports no
            // change and completes while the first reply is in flight.
            await model.refresh()
        }
        await model.refresh()
        #expect(model.chats.map(\.id) == [7])
    }

    @Test func stalePagesAndVersionsDoNotReplaceTheSelectedChat() async {
        let core = CopilotReads(noHandle: .init())
        let model = CopilotModel(core: core)
        await model.open(7)
        core.beforeReply = { await model.open(8) }
        await model.older()
        #expect(model.chat == 8)
        #expect(model.title == "Chat 8")
        #expect(model.more)
        core.beforeReply = {
            await model.open(7)
            await model.open(8)
        }
        await model.show(message: 4)
        #expect(model.chat == 8)
        #expect(model.title == "Chat 8")
        #expect(model.more)
    }
}

/// The card's page loads only its own string, once; everything after it
/// stays in the card.
struct CopilotPagePolicyTests {
    @Test func onlyThePagesOwnStringLoadsAndOnlyFirst() {
        #expect(CopilotPagePolicy.allows(URL(string: "about:blank"), first: true))
        #expect(!CopilotPagePolicy.allows(URL(string: "about:blank"), first: false))
        #expect(!CopilotPagePolicy.allows(nil, first: true))
        let refused = [
            "about:blank#x", "about:blank?x", "about:srcdoc",
            "https://example.org/", "http://127.0.0.1/", "file:///etc/passwd", "ftp://x/", "wss://x/",
            "hearth://files/all/Welcome.txt", "hearthtalk://room/1", "tel:123", "mailto:a@b.c",
            "sms:123", "itms-services://?action=download-manifest", "javascript:alert(1)",
            "data:text/html,<p>x</p>", "blob:https://x/1",
        ]
        for u in refused {
            #expect(!CopilotPagePolicy.allows(URL(string: u), first: true), "\(u) must stay out")
            #expect(!CopilotPagePolicy.allows(URL(string: u), first: false), "\(u) must stay out")
        }
    }
}
