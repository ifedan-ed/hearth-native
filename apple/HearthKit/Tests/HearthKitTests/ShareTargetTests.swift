// The share sheet's routing, the names shared files keep, Files' folder
// and uploads, and New text file with its editor, over FakeCore.

import Foundation
import HearthCore
import ShareKit
import Testing
@testable import HearthKit

@MainActor
struct ShareTargetTests {
    @Test func filesForFilesAndPhotosNoteForWordsAndLinks() {
        #expect(ShareRouting.destination(for: [.picture]) == .files)
        #expect(ShareRouting.destination(for: [.picture, .picture, .picture, .picture, .picture]) == .files)
        #expect(ShareRouting.destination(for: [.movie]) == .files)
        #expect(ShareRouting.destination(for: [.file]) == .files)
        // A page shared with its picture: the picture is a file.
        #expect(ShareRouting.destination(for: [.link, .picture]) == .files)
        #expect(ShareRouting.destination(for: [.link]) == .note)
        #expect(ShareRouting.destination(for: [.text, .link]) == .note)
        #expect(ShareRouting.destination(for: []) == .note)
    }

    @Test func aSharedFileKeepsItsOwnNameAndFormat() {
        let at = Date(timeIntervalSince1970: 1_765_375_402) // 2025-12-10 14:03:22 UTC
        let utc = TimeZone(identifier: "UTC")!
        // Photos' name with the format the camera kept (no conversion).
        #expect(ShareNames.name(suggested: "IMG_0412", extensions: ["heic"], fileName: "x.heic", kind: .picture,
                                at: at, timeZone: utc) == "IMG_0412.heic")
        #expect(ShareNames.name(suggested: "IMG_0413.JPG", extensions: ["jpeg", "jpg"], fileName: nil, kind: .picture,
                                at: at, timeZone: utc) == "IMG_0413.JPG")
        // No name from the provider: the file's own.
        #expect(ShareNames.name(suggested: nil, extensions: ["pdf"], fileName: "Lease.pdf", kind: .file,
                                at: at, timeZone: utc) == "Lease.pdf")
        // Neither: the kind and the time.
        #expect(ShareNames.name(suggested: " ", extensions: ["heic"], fileName: nil, kind: .picture,
                                at: at, timeZone: utc) == "Photo 2025-12-10 14.03.22.heic")
        #expect(ShareNames.dated(.movie, ext: "mov", at: at, timeZone: utc) == "Video 2025-12-10 14.03.22.mov")
        // A name the system made up (a temporary copy named by a UUID) is
        // no name: the kind and the time, with the file's own extension.
        let uuid = "91638622-C8C2-4FC5-9840-5D9F27CBA7CD"
        #expect(ShareNames.name(suggested: nil, extensions: ["mov"], fileName: "\(uuid).MOV", kind: .movie,
                                at: at, timeZone: utc) == "Video 2025-12-10 14.03.22.MOV")
        #expect(ShareNames.name(suggested: uuid, extensions: ["mov"], fileName: "\(uuid)_L0_001.mp4", kind: .movie,
                                at: at, timeZone: utc) == "Video 2025-12-10 14.03.22.mp4")
        #expect(ShareNames.name(suggested: nil, extensions: ["heic"], fileName: uuid, kind: .picture,
                                at: at, timeZone: utc) == "Photo 2025-12-10 14.03.22.heic")
        #expect(!ShareNames.madeUp("IMG_0412.MOV") && !ShareNames.madeUp("Notes 91638622.txt"))
        #expect(ShareNames.dated(.text, ext: "txt", at: at, timeZone: utc) == "Text 2025-12-10 14.03.22.txt")
    }

    @Test func namesOfOneShareAreMadeDistinct() {
        #expect(ShareNames.distinct(["FullSizeRender.jpeg", "FullSizeRender.jpeg", "IMG_1.heic", "fullsizerender.jpeg"])
            == ["FullSizeRender.jpeg", "FullSizeRender (2).jpeg", "IMG_1.heic", "fullsizerender (3).jpeg"])
        #expect(ShareNames.distinct(["Notes", "Notes"]) == ["Notes", "Notes (2)"])
    }

    @Test func filesOffersTheLastFolderAndQueuesEveryItemUnderItsName() async throws {
        let core = FakeCore()
        let store = MemoryStore()
        let items = (1...5).map { StagedShare(file: URL(fileURLWithPath: "/staged/\($0)/IMG_000\($0).HEIC"), name: "IMG_000\($0).HEIC", kind: .picture) }
        let first = ShareToFiles(items: items, core: core, store: store, userId: 4)
        #expect(first.folder == "/")
        #expect(first.folderShown == "My files")
        first.folder = "/Photos/Trips"
        #expect(first.folderShown == "Photos › Trips")
        try await first.queue()
        #expect(core.calls.filter { $0.hasPrefix("upload") } == (1...5).map { "upload new IMG_000\($0).HEIC /Photos/Trips true" })
        // The next share offers that folder, for that account only.
        #expect(ShareToFiles(items: [], core: core, store: store, userId: 4).folder == "/Photos/Trips")
        #expect(ShareToFiles(items: [], core: core, store: store, userId: 5).folder == "/")
    }

    @Test func twoPhotosOfTheSameNameAreBothUploaded() async throws {
        let core = FakeCore()
        let items = [1, 2].map { StagedShare(file: URL(fileURLWithPath: "/staged/\($0)/FullSizeRender.jpeg"), name: "FullSizeRender.jpeg", kind: .picture) }
        let share = ShareToFiles(items: items, core: core, store: MemoryStore(), userId: 1)
        try await share.queue()
        #expect(core.calls.filter { $0.hasPrefix("upload") } == ["upload new FullSizeRender.jpeg / true", "upload new FullSizeRender (2).jpeg / true"])
    }

    /// Save that stops half way: what was queued is off the sheet and the
    /// core's, so Save again never sends it twice.
    @Test func aSaveTriedAgainSendsOnlyTheRest() async throws {
        let core = FakeCore()
        let items = ["a", "b", "c"].map { StagedShare(file: URL(fileURLWithPath: "/staged/\($0)"), name: $0, kind: .file) }
        let share = ShareToFiles(items: items, core: core, store: MemoryStore(), userId: 1)
        core.refuseUploadOf = "b"
        await #expect(throws: CoreError.self) { try await share.queue() }
        #expect(share.items.map(\.name) == ["b", "c"])
        #expect(share.queued == [items[0].file])
        core.refuseUploadOf = nil
        try await share.queue()
        #expect(core.calls.filter { $0.hasPrefix("upload new") }
            == ["upload new a / true", "upload new b / true", "upload new c / true"])
        #expect(share.queued == Set(items.map(\.file)))
    }

    @Test func newTextFileIsMadeAsTheWebNamesItAndSavedAsAnEdit() async throws {
        let core = FakeCore()
        let files = FilesModel(core: core, budgets: budgets())
        let made = await files.newTextFile(in: "/Documents")
        #expect(core.calls.last == "office import /Documents Text.txt ")
        #expect(made?.name == "Text.txt")
        #expect(made?.isPlainText == true)

        let local = FileManager.default.temporaryDirectory.appendingPathComponent("text-\(UUID().uuidString).txt")
        try Data("Shopping\n".utf8).write(to: local)
        defer { try? FileManager.default.removeItem(at: local) }
        core.openFileLocal = local.path
        let editor = TextFileModel(entry: try #require(made), files: files)
        await editor.load()
        #expect(editor.text == "Shopping\n")
        #expect(!editor.changed)
        editor.text += "Milk\n"
        #expect(editor.changed)
        #expect(editor.save())
        #expect(!editor.changed)
        #expect(core.calls.last == "save edit /Documents/Text.txt Shopping\nMilk\n")
    }

    /// Markdown opens formatted, its source is edited and saved, and it is
    /// formatted again; a file one may only view, or in another encoding,
    /// is shown and not edited.
    @Test func markdownIsShownThenEdited() async throws {
        let core = FakeCore()
        let files = FilesModel(core: core, budgets: budgets())
        let local = FileManager.default.temporaryDirectory.appendingPathComponent("plan-\(UUID().uuidString).md")
        try Data("# Harbour\n".utf8).write(to: local)
        defer { try? FileManager.default.removeItem(at: local) }
        core.openFileLocal = local.path
        let plan = TextFileModel(entry: entry("/Plan.md"), files: files)
        await plan.load()
        #expect(plan.loaded && plan.mayEdit && !plan.editing)
        plan.edit()
        plan.text += "Lamps\n"
        #expect(await plan.finish() == false)
        #expect(!plan.editing)
        #expect(core.calls.contains("save edit /Plan.md # Harbour\nLamps\n"))
        #expect(await plan.finish())

        // A .txt opens in the editor, and Done closes it.
        let words = TextFileModel(entry: entry("/Words.txt"), files: files)
        await words.load()
        #expect(words.editing)
        #expect(await words.finish())

        var only = entry("/Rules.txt")
        only.perms = 1
        let rules = TextFileModel(entry: only, files: files)
        await rules.load()
        #expect(rules.loaded && !rules.mayEdit && !rules.editing)

        try Data([0x63, 0x61, 0x66, 0xE9]).write(to: local)
        let old = TextFileModel(entry: entry("/Old.txt"), files: files)
        await old.load()
        #expect(old.text == "caf\u{E9}" && !old.mayEdit)
    }
}
