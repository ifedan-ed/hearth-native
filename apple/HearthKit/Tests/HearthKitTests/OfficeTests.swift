// New's documents and documents handed over by other apps, over FakeCore.

import Foundation
import HearthCore
import Testing
@testable import HearthKit

@MainActor
struct OfficeTests {
    @Test func newStartsWithTheWebsNameAndShowsTheFormatsExtension() async {
        let core = FakeCore()
        let m = NewDocumentModel(kind: .spreadsheet, dir: "/Documents", format: "ooxml", core: core)
        #expect(m.name == "Spreadsheet")
        #expect(m.fileName == "Spreadsheet.xlsx")
        let odf = NewDocumentModel(kind: .presentation, dir: "/", format: "odf", core: core)
        #expect(odf.fileName == "Presentation.odp")
        m.name = "  "
        #expect(!m.mayCreate)
        #expect(m.fileName == "Spreadsheet.xlsx")
    }

    @Test func templatesOfTheKindOnlyAndTheirExtension() async {
        let core = FakeCore()
        core.templates = [
            OfficeTemplate(id: 7, kind: .document, name: "Letter", ext: "dotx"),
            OfficeTemplate(id: 8, kind: .spreadsheet, name: "Budget", ext: "xlsx"),
        ]
        let m = NewDocumentModel(kind: .document, dir: "/", format: "ooxml", core: core)
        await m.loadTemplates()
        #expect(m.templates.map(\.name) == ["Letter"])
        m.template = 7
        m.name = "To the school"
        #expect(m.fileName == "To the school.dotx")
        let made = await m.create()
        #expect(made?.id == 70)
        #expect(core.calls.last == "office new / document To the school 7")
    }

    @Test func createSendsTheTrimmedNameAndShowsHearthsRefusal() async {
        let core = FakeCore()
        let m = NewDocumentModel(kind: .document, dir: "/Documents", format: "ooxml", core: core)
        m.name = " Plan "
        #expect(await m.create() != nil)
        #expect(core.calls.last == "office new /Documents document Plan blank")
        core.officeAnswer = .failure(.Refused(status: 422, code: "bad_name", message: "That name cannot be used"))
        #expect(await m.create() == nil)
        #expect(m.error == "That name cannot be used")
        #expect(!m.busy)
    }

    @Test func onlyOfficeFilesAreTaken() {
        #expect(OfficeImport.accepts(URL(fileURLWithPath: "/x/Inbox/Report.DOCX")))
        #expect(OfficeImport.accepts(URL(fileURLWithPath: "/x/Sheet.ods")))
        #expect(!OfficeImport.accepts(URL(fileURLWithPath: "/x/photo.jpg")))
        #expect(!OfficeImport.accepts(URL(string: "https://hearth.test/a.docx")!))
    }

    @Test func aHandedOverFileGoesToTheLastFolderAndItsInboxCopyGoes() async throws {
        let core = FakeCore()
        let store = MemoryStore()
        let inbox = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
            .appendingPathComponent("Inbox", isDirectory: true)
        try FileManager.default.createDirectory(at: inbox, withIntermediateDirectories: true)
        let file = inbox.appendingPathComponent("Minutes.docx")
        try Data("minutes".utf8).write(to: file)

        // First: My files is offered; the person picks a folder.
        let first = OfficeImport(file: file, core: core, store: store, userId: 1)
        #expect(first.folder == "/")
        #expect(first.name == "Minutes.docx")
        first.folder = "/Documents"
        let made = await first.bring()
        #expect(made?.path == "/Documents/Minutes.docx")
        #expect(core.calls.last == "office import /Documents Minutes.docx minutes")
        #expect(!FileManager.default.fileExists(atPath: file.path), "the system's Inbox copy is removed")

        // Next time the folder used last is offered.
        let other = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID()).xlsx")
        try Data("x".utf8).write(to: other)
        let second = OfficeImport(file: other, core: core, store: store, userId: 1)
        #expect(second.folder == "/Documents")
        // A file outside an Inbox is the other app's: it stays.
        core.officeAnswer = .failure(.Offline)
        #expect(await second.bring() == nil)
        #expect(second.error != nil)
        #expect(FileManager.default.fileExists(atPath: other.path))
        // A failed one leaves the remembered folder as it was.
        second.folder = "/Photos"
        _ = await second.bring()
        #expect(OfficeImport(file: other, core: core, store: store, userId: 1).folder == "/Documents")
    }

    @Test func theFolderReadsAsEveryFolderOnTheWay() {
        let file = URL(fileURLWithPath: "/nowhere/Minutes.docx")
        let shown = OfficeImport(file: file, core: FakeCore(), store: MemoryStore(), userId: 1)
        shown.folder = "/Documents/Projects/2026/Quarterly reports"
        #expect(shown.folderShown == "Documents › Projects › 2026 › Quarterly reports")
    }

    @Test func typstNameFollowsTheChoiceUntilTyped() async {
        let core = FakeCore()
        let m = FilesModel(core: core, budgets: budgets()).newTypst(in: "/Documents")
        #expect(m.fileName == "Document.typ")
        m.choose(.letter)
        #expect(m.name == "Letter")
        m.name = "To Ada.typ"
        m.choose(.cv)
        #expect(m.name == "To Ada.typ")
        #expect(m.fileName == "To Ada.typ")
        #expect(await m.create()?.id == 72)
        #expect(core.calls.last == "typst new /Documents To Ada.typ cv")
    }

    @Test func typstAndOfficeOpenInHearthsEditors() {
        #expect(entry("/Docs/Essay one.typ", id: 9).webPath == "/typst/9")
        #expect(entry("/Docs/Essay one.typ", id: 9).madePath == "/typst/9?edit=1")
        #expect(entry("/Plan.docx", id: 5).webPath == "/office/5")
        #expect(entry("/Plan.docx", id: 5).madePath == "/office/5")
    }
}
