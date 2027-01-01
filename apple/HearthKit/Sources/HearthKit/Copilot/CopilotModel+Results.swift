// What the Copilot made and what is saved from a chat: a page's HTML, a
// picture's file, a presentation's, report's or infographic's state, its
// slides and poster, the files behind Download (for the share sheet), and
// saving to Files (a made thing, a picture, a page, an answer as
// Markdown, PDF, Word, PowerPoint or Excel). Attachments from Files and
// from the device (a photo, a document, a photo just taken, a scan's
// pages), and an attached picture's preview.

import Foundation
import HearthCore

extension CopilotModel {
    /// Hearth's link to a place in Files (`/files/all/<path>`, each name
    /// escaped), which the app opens natively.
    public static func filesLink(_ path: String) -> String {
        "/files/all" + path.split(separator: "/", omittingEmptySubsequences: false).map {
            String($0).addingPercentEncoding(withAllowedCharacters: .urlPathAllowed.subtracting(CharacterSet(charactersIn: "/"))) ?? String($0)
        }.joined(separator: "/")
    }

    /// A page's HTML (the result card's page), fetched with the session.
    public func page(_ key: String) async -> String? {
        do { return try await core.page(key: key) } catch {
            say(error)
            return nil
        }
    }

    /// A picture's file on the device (a figure's dark version on dark).
    public func picture(_ key: String, dark: Bool) async -> String? {
        try? await core.picture(key: key, dark: dark)
    }

    /// A presentation's, report's or infographic's state.
    public func made(_ kind: String, _ key: String) async -> CopilotMade? {
        try? await core.made(kind: kind, key: key)
    }

    /// A slide's picture (SVG) on the device.
    public func slide(_ key: String, _ n: UInt32, version: String) async -> String? {
        try? await core.slide(key: key, n: n, version: version)
    }

    /// An infographic's poster (SVG) on the device.
    public func poster(_ key: String) async -> String? {
        try? await core.poster(key: key)
    }

    /// Switches a presentation to another theme.
    public func retheme(_ key: String, _ theme: String) async -> CopilotMade? {
        do { return try await core.retheme(key: key, theme: theme) } catch {
            say(error)
            return nil
        }
    }

    /// A made thing's file (the .pptx, .docx, poster), for the share sheet.
    public func madeFile(_ kind: String, _ key: String, title: String) async -> URL? {
        do { return URL(fileURLWithPath: try await core.madeFile(kind: kind, key: key, title: title)) } catch {
            say(error)
            return nil
        }
    }

    /// A picture's whole file, for the share sheet.
    public func pictureFile(_ key: String, title: String) async -> URL? {
        do { return URL(fileURLWithPath: try await core.pictureFile(key: key, title: title)) } catch {
            say(error)
            return nil
        }
    }

    /// Saves a made thing to Files; says where, with Show.
    public func saveMade(_ kind: String, _ key: String) async -> CopilotSaved? {
        await saving { try await self.core.saveMade(kind: kind, key: key) }
    }

    /// Saves a picture to Files.
    public func savePicture(_ key: String) async -> CopilotSaved? {
        await saving { try await self.core.savePicture(key: key) }
    }

    /// Saves a page to Files.
    public func savePage(_ key: String) async -> CopilotSaved? {
        await saving { try await self.core.savePage(key: key) }
    }

    /// Saves an answer (its run) with its sources to Files as `format`
    /// (`md`, `pdf`, `docx`, `pptx`, `xlsx`).
    public func saveAnswer(run: Int64, format: String) async -> CopilotSaved? {
        guard let id = chat, id != 0 else { return nil }
        return await saving { try await self.core.saveAnswer(chat: id, run: run, format: format) }
    }

    private func saving(_ save: () async throws -> CopilotSaved) async -> CopilotSaved? {
        do {
            let s = try await save()
            let name = s.path.split(separator: "/").last.map(String.init) ?? s.path
            tell(CopilotBanner(text: "Saved \(name)", link: Self.filesLink(s.path)))
            return s
        } catch {
            say(error)
            return nil
        }
    }

    /// Attaches a file of Files (its id) to the next question.
    public func attach(_ file: Int64) async {
        await adding { try await core.attach(file: file) }
    }

    /// An attachment made for a composer that has since closed must
    /// never go out with a question in another chat.
    private func adding(_ request: () async throws -> CopilotAttachment) async {
        let owner = composer
        do {
            let result = try await request()
            guard owner == composer else {
                try? await core.unattach(id: result.id)
                return
            }
            attached.append(result)
        } catch {
            if owner == composer { say(error) }
        }
    }

    /// Uploads a file of the device (a photo, a document; a copy the app
    /// made, removed once sent) to attach to the next question; Hearth
    /// keeps it in "Copilot uploads".
    public func upload(_ file: URL, name: String, mime: String) async {
        let owner = composer
        uploading.append(name)
        defer {
            if owner == composer, let i = uploading.firstIndex(of: name) { uploading.remove(at: i) }
            try? FileManager.default.removeItem(at: file)
        }
        await adding { try await core.upload(path: file.path, name: name, mime: mime) }
    }

    /// A file picked for the next question could not be read: said, while
    /// its composer (``composer``) is still open.
    public func unread(for picker: UUID) {
        if picker == composer { failed(FileWords.unread) }
    }

    /// A photo just taken (the camera's JPEG, alone in a folder of its
    /// own), uploaded as a picked photo is; the folder goes with it.
    public func upload(taken file: URL, for picker: UUID? = nil) async {
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        if let picker, picker != composer { return }
        await upload(file, name: file.lastPathComponent, mime: "image/jpeg")
    }

    /// A scan's pages (the scanner's JPEG files, in a folder of the scan's
    /// own), each uploaded as a picture, in order, named as Scan's
    /// pictures are. Pictures, not one PDF: a model that sees pictures
    /// reads them at once, while a scanned PDF has no text for the
    /// Copilot until Hearth's recognition has read it. The folder goes
    /// with them.
    public func upload(scan pages: [URL], name: String = ScanNames.defaultName(), for picker: UUID? = nil) async {
        defer { if let dir = pages.first?.deletingLastPathComponent() { try? FileManager.default.removeItem(at: dir) } }
        let owner = picker ?? composer
        for (i, page) in pages.enumerated() {
            guard owner == composer else { return }
            await upload(page, name: ScanNames.fileName(name, pdf: false, page: pages.count > 1 ? i + 1 : nil), mime: "image/jpeg")
        }
    }

    /// Takes an attachment off.
    public func unattach(_ a: CopilotAttachment) async {
        let owner = composer
        attached.removeAll { $0.id == a.id }
        do { try await core.unattach(id: a.id) } catch {
            if owner == composer { say(error) }
        }
    }

    /// An attached picture's small preview on the device.
    public func preview(_ attachment: Int64, side: UInt32 = 256) async -> String? {
        try? await core.preview(attachment: attachment, side: side)
    }
}
