// The PDF screen's model over the real core, against the stand-in: open,
// the outline and the form's order, annotate (pen, shape, text box,
// eraser), undo and redo, fill fields of every kind, save through the
// conditional upload, and the web side reads what the app made; then
// sign with a signature saved on Hearth; a form locked against changes
// filled and signed in its signature field, its refusals said first.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
import HearthCore
import Testing
@testable import HearthKit

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct PdfStandinTests {
    static let form = "/Documents/Harbour form.pdf"

    /// Waits up to `seconds` for `condition`.
    private func eventually(_ seconds: Double = 20, _ condition: () -> Bool) async throws {
        for _ in 0..<Int(seconds * 20) where !condition() {
            try await Task.sleep(for: .milliseconds(50))
        }
        #expect(condition())
    }

    /// What the web reads from the stored PDF (the stand-in's check).
    private func webSide(_ path: String) async throws -> String {
        let q = path.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed)!
        let (data, _) = try await URLSession.shared.data(from: URL(string: standin! + "/standin/pdf?path=" + q)!)
        return String(decoding: data, as: UTF8.self)
    }

    /// Close with a field still active. The original model must own
    /// both the consent question and a retry after the local write.
    @Test func closeWaitsForConsentAndForTheUploadQueue() async throws {
        let local = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".pdf")
        let (data, _) = try await URLSession.shared.data(from: URL(string: standin! + "/standin/signed-form.pdf")!)
        try data.write(to: local)
        defer { try? FileManager.default.removeItem(at: local) }
        let core = FakeCore()
        core.kept = account(apps: ["files"])
        core.openFileLocal = local.path
        core.refuseEdit = true
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: MemoryStore())
        app.openPdf(entry("/signed.pdf", id: 871))
        let m = try #require(app.pdf)
        // The first page shows before the form's fields are read.
        try await eventually { m.phase == .ready && !m.fieldOrder.isEmpty }
        m.goToField(0)
        m.editFieldText("Discard")
        app.closePdf()
        try await eventually { m.askSignatures && !m.closing }
        #expect(app.pdf === m)
        m.declineSignatures()
        #expect(m.fieldText.isEmpty)
        m.editFieldText("Ada")
        app.closePdf()
        try await eventually { m.askSignatures && !m.closing }
        #expect(app.pdf === m)
        #expect(m.fieldText == "Ada")
        m.agreeSignaturesMayBreak()
        app.closePdf()
        try await eventually { app.pdfCloseFailure != nil }
        #expect(app.pdf === m)
        let first = try #require(app.pdfCloseFailure)
        #expect(first.words == CoreErrors.message(CoreError.Offline))
        app.answerPdfClose(.retry, for: first)
        try await eventually { app.pdfCloseFailure != nil }
        let second = try #require(app.pdfCloseFailure)
        app.answerPdfClose(.cancel, for: first)
        app.answerPdfClose(.discard, for: first)
        #expect(app.pdfCloseFailure?.id == second.id)
        #expect(app.pdf === m)
        core.refuseEdit = false
        m.notice = "Signed"
        app.answerPdfClose(.retry, for: second)
        try await eventually { app.pdf == nil }
        #expect(core.calls.filter { $0.hasPrefix("save edit /signed.pdf ") }.count == 1)
        let stored = try PdfDocument.open(path: local.path, password: nil)
        #expect(stored.formFields().first { $0.name == "name" }?.value == ["Ada"])

        // No changes and an unrelated notice must not trap a close.
        app.openPdf(entry("/signed.pdf", id: 871))
        let reopened = try #require(app.pdf)
        try await eventually { reopened.phase == .ready && !reopened.fieldOrder.isEmpty }
        reopened.notice = "Signed"
        #expect(await reopened.saveForClose() == .saved)

        // A persistent failure always leaves an explicit way out.
        core.refuseEdit = true
        reopened.goToField(0)
        reopened.editFieldText("Leave")
        app.closePdf()
        try await eventually { reopened.askSignatures && !reopened.closing }
        reopened.agreeSignaturesMayBreak()
        app.closePdf()
        try await eventually { app.pdfCloseFailure != nil }
        let issue = try #require(app.pdfCloseFailure)
        app.answerPdfClose(.cancel, for: issue)
        #expect(app.pdf === reopened)
        app.closePdf()
        try await eventually { app.pdfCloseFailure != nil }
        let last = try #require(app.pdfCloseFailure)
        app.answerPdfClose(.discard, for: last)
        #expect(app.pdf == nil && app.pdfCloseFailure == nil)
    }

    @Test func annotateFillSaveAndSign() async throws {
        let (core, dir) = try makeCore(MemorySecrets())
        _ = try await core.signIn(login: "demo", password: "demo")
        _ = try await core.refreshFolder(path: "/Documents")
        let entry = try #require(try core.fileEntry(path: Self.form))
        let m = PdfModel(core: core, entry: entry, cacheDir: dir.appendingPathComponent("cache"))
        await m.open()
        #expect(m.phase == .ready)
        #expect(m.sizes.count == 2)
        #expect(m.outline.map(\.title) == ["Harbour", "Tides", "Charts"])
        #expect(m.fieldOrder.map(\.name) == ["name", "agree", "size", "colour"])
        #expect(m.mayEdit)

        // Search: a hit on each page, its context whole words of its own
        // line (it once began mid-word in the line before).
        m.search("harbour office")
        try await eventually { m.hits.count == 2 && !m.searching }
        #expect(m.hits.allSatisfy { $0.context.hasPrefix("The harbour office lists wind") }, "\(m.hits.map(\.context))")

        // Annotate: the shown copy changes, the history grows; the
        // eraser takes the oval, undo brings it back, redo takes it again.
        let v0 = m.version
        m.ink(page: 0, strokes: [[PdfPoint(x: 80, y: 80), PdfPoint(x: 160, y: 90)]])
        m.shape(page: 1, .oval(rect: PdfRect(x0: 80, y0: 600, x1: 200, y1: 680)))
        m.textBox(page: 0, at: PdfPoint(x: 300, y: 120), text: "Low tide")
        m.erase(page: 1, at: PdfPoint(x: 140, y: 640))
        m.undo()
        await m.settle()
        #expect(m.version > v0)
        #expect(m.canRedo)
        m.redo()
        m.markBox(page: 0, at: PdfPoint(x: 120, y: 170), mark: .tick)
        m.markBox(page: 0, at: PdfPoint(x: 180, y: 170), mark: .cross)
        m.markBox(page: 0, at: PdfPoint(x: 240, y: 170), mark: .dot)
        m.erase(page: 0, at: PdfPoint(x: 240, y: 170))

        // Every kind of field, the first found by its place on the page.
        let w = try #require(m.fieldOrder.first?.widgets.first)
        #expect(m.fieldAt(page: Int(w.page), at: PdfPoint(x: (w.rect.x0 + w.rect.x1) / 2, y: (w.rect.y0 + w.rect.y1) / 2)) == 0)
        m.goToField(0)
        m.editFieldText("Ada!")
        m.editFieldText("Ada")
        m.useTool(.tick)
        #expect(m.field == nil)
        await m.settle()
        m.goToField(0)
        #expect(m.fieldText == "Ada")
        m.editFieldText("")
        m.goToField(1)
        await m.settle()
        #expect((m.fieldOrder.first?.value.first ?? "").isEmpty)
        m.goToField(0)
        m.editFieldText("Ada")
        m.fill("agree", .check(on: true))
        let large = try #require(m.fieldOrder[2].widgets.compactMap(\.onState).first { $0 != "small" })
        m.fill("size", .radio(selected: large))
        let blue = try #require(m.fieldOrder[3].options.first { $0.label == "Blue" })
        m.fill("colour", .choice(values: [blue.export]))
        await m.settle()
        #expect(m.fields.first { $0.name == "colour" }?.value == [blue.export])

        // Saved and sent: the web reads the same comments and values.
        let upload = try #require(await m.save())
        _ = try await core.runTransfers(budgetMs: 30_000, only: [upload])
        let web = try await webSide(Self.form)
        #expect(web.contains("\"kind\":\"Ink\""))
        #expect(web.components(separatedBy: "\"kind\":\"Stamp\"").count - 1 == 2)
        #expect(web.contains("\"kind\":\"FreeText\""))
        #expect(!web.contains("\"kind\":\"Circle\""))
        #expect(web.contains("\"name\":[\"Ada\"]"))
        #expect(web.contains("\"size\":[\"\(large)\"]"))
        #expect(web.contains("\"colour\":[\"\(blue.export)\"]"))
        #expect(!m.canUndo)

        // Sign with a drawn signature saved on Hearth.
        let id = try await core.addSignature(role: .signature, source: .drawn, png: Self.dot)
        let level = await m.sign(at: SignPlace(page: 0, x: 72, y: 650, width: 170, height: 56, field: nil), signature: id, with: .hearth, nameDate: false)
        #expect(level == "B-B")
        #expect(try await webSide(Self.form).contains("\"markId\":\(id)"))
        // "Show name and date" off reaches Hearth.
        #expect(try await webSide(Self.form).contains("\"hideDetails\":true"))
        try await eventually { m.phase == .ready }
        m.close()
    }

    /// A form locked against changes (encrypted, /P -1052) that allows
    /// filling and signing: a tap away from its signature field is
    /// refused before anything is sent, a tap near the field finds it, the
    /// value typed and the picture in the field reach Hearth.
    @Test func lockedFormSignedInItsField() async throws {
        let path = "/Documents/Locked form.pdf"
        let (core, dir) = try makeCore(MemorySecrets())
        _ = try await core.signIn(login: "demo", password: "demo")
        _ = try await core.refreshFolder(path: "/Documents")
        let entry = try #require(try core.fileEntry(path: path))
        let m = PdfModel(core: core, entry: entry, cacheDir: dir.appendingPathComponent("cache"))
        await m.open()
        #expect(m.phase == .ready)
        #expect(m.mayEdit)

        let field = try #require(await m.firstSignatureField())
        #expect(field.name == "signature")
        let near = PdfPoint(x: field.rect.x1 + 10, y: (field.rect.y0 + field.rect.y1) / 2)
        #expect(await m.signatureField(page: 0, near: near)?.name == "signature")
        #expect(await m.signatureField(page: 0, near: PdfPoint(x: 300, y: 100)) == nil)
        #expect(await m.signRefusal(inField: true, with: .picture) == nil)
        #expect(await m.signRefusal(inField: false, with: .picture) == "This form only allows signing in its signature boxes")
        #expect(await m.signRefusal(inField: true, with: .hearth) != nil)

        // Field edits carry PNG bytes, not a mark ID. The stand-in finds
        // the first matching picture, so use a different mark from the
        // other test on this account (a two-pixel blue line).
        let line = try #require(Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGNgYGj4D8IACgMC/xWkiBMAAAAASUVORK5CYII="))
        let id = try await core.addSignature(role: .signature, source: .drawn, png: line)
        var place = SignPlace(page: 0, x: field.rect.x0, y: field.rect.y0, width: field.rect.x1 - field.rect.x0,
                              height: field.rect.y1 - field.rect.y0, field: nil)
        // Drawn on the page: refused up front, nothing is sent.
        #expect(await m.sign(at: place, signature: id, with: .picture) == nil)
        #expect(m.notice == "This form only allows signing in its signature boxes")
        #expect(!(try await webSide(path)).contains("\"markId\""))
        m.notice = nil

        // Sign directly from a text field without tapping Done.
        m.goToField(0)
        m.editFieldText("Ada!")
        m.editFieldText("Ada")
        // A background save queued the draft but no transfer has run.
        // Sign must wait for that upload even without another edit.
        #expect(await m.save() != nil)
        #expect(!(try await webSide(path)).contains("\"name\":[\"Ada\"]"))
        let before = m.version
        place.field = field.name
        let level = await m.sign(at: place, signature: id, with: .picture)
        #expect(level == "picture", "\(m.notice ?? "")")
        let web = try await webSide(path)
        #expect(web.contains("\"name\":[\"Ada\"]"), "\(web)")
        #expect(web.contains("\"field\":\"signature\""), "\(web)")
        #expect(web.contains("\"markId\":\(id)"), "\(web)")
        #expect(m.phase == .ready)
        #expect(m.version > before)
        #expect(m.tool == .read)
        #expect(m.field == nil)
        #expect(m.fieldOrder.first?.value.first == "Ada")
        m.close()
    }

    /// A 1 x 1 PNG.
    static let dot = Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")!
}
