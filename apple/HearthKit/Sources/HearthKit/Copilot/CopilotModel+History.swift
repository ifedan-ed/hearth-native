// The chats' history as the web's (History.tsx): a chat renamed, pinned,
// moved to a folder, archived, shared by link (its link copied), deleted
// with Undo; folders made, renamed, deleted, made projects; the search
// through the person's questions and answers, and the archive. The
// list's grouping (pinned, folders, the rest) is worked out here so the
// views only draw it.

import Foundation
import HearthCore

extension CopilotModel {
    /// How long Undo is offered before a deleted chat goes (the web's).
    static let undoFor: Duration = .seconds(7)

    /// The pinned chats.
    public var pinned: [CopilotChat] { chats.filter(\.pinned) }

    /// The chats in no folder that are not pinned.
    public var loose: [CopilotChat] { chats.filter { !$0.pinned && $0.folder == 0 } }

    /// A folder's chats (pinned ones too: the folder is where they live).
    public func chats(in folder: Int64) -> [CopilotChat] { chats.filter { $0.folder == folder } }

    /// A chat as it is now.
    func changed(_ c: CopilotChat) {
        if let i = chats.firstIndex(where: { $0.id == c.id }) { chats[i] = c }
        if c.id == chat, !c.title.isEmpty { title = c.title }
        reload()
    }

    private func change(_ id: Int64, _ change: CopilotChatChange) async -> CopilotChat? {
        do {
            let c = try await core.change(id: id, change: change)
            changed(c)
            return c
        } catch {
            say(error)
            return nil
        }
    }

    private static let unchanged = CopilotChatChange(title: nil, pinned: nil, folder: nil, archived: nil)

    /// Renames chat `id`.
    public func rename(_ id: Int64, to title: String) async {
        let t = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !t.isEmpty else { return }
        var c = Self.unchanged
        c.title = t
        _ = await change(id, c)
    }

    /// Pins or unpins chat `id`.
    public func pin(_ id: Int64, _ on: Bool) async {
        var c = Self.unchanged
        c.pinned = on
        _ = await change(id, c)
    }

    /// Moves chat `id` into `folder` (0: out of any folder).
    public func move(_ id: Int64, to folder: Int64) async {
        var c = Self.unchanged
        c.folder = folder
        _ = await change(id, c)
    }

    /// Archives chat `id` (out of the list; in the archive) or brings it
    /// back.
    public func archive(_ id: Int64, _ on: Bool) async {
        var c = Self.unchanged
        c.archived = on
        guard await change(id, c) != nil else { return }
        if on, chat == id { close() }
        if !on {
            _ = try? await core.refreshChats()
            reload()
        }
    }

    /// Shares chat `id` by link (anyone signed in to this Hearth may read
    /// it): the link, to copy. Nil when it could not be shared.
    public func share(_ id: Int64) async -> String? {
        do {
            let c = try await core.share(id: id, on: true)
            changed(c)
            return core.shareLink(token: c.share)
        } catch {
            say(error)
            return nil
        }
    }

    /// The address of a shared chat's link.
    public func link(of c: CopilotChat) -> String? {
        c.share.isEmpty ? nil : core.shareLink(token: c.share)
    }

    /// Stops sharing chat `id`.
    public func stopSharing(_ id: Int64) async {
        do { changed(try await core.share(id: id, on: false)) } catch { say(error) }
    }

    /// Deletes chat `id` after a few seconds, Undo offered meanwhile (the
    /// web's); it leaves the list at once.
    public func delete(_ id: Int64) {
        let name = chats.first { $0.id == id }?.title ?? ""
        if chat == id { close() }
        deleting[id]?.cancel()
        deleting[id] = Task { [weak self] in
            try? await Task.sleep(for: Self.undoFor)
            guard let self, !Task.isCancelled else { return }
            await self.deleteNow(id)
        }
        reload()
        tell(CopilotBanner(text: name.isEmpty ? "Chat deleted" : "Deleted \(name)", undo: id))
    }

    /// Takes a deletion back while Undo is offered.
    public func undoDelete(_ id: Int64) {
        deleting.removeValue(forKey: id)?.cancel()
        bannerSeen()
        reload()
    }

    /// Deletes chat `id` on Hearth now (Undo's time is over, or the app
    /// is leaving).
    public func deleteNow(_ id: Int64) async {
        deleting.removeValue(forKey: id)
        do { try await core.delete(id: id) } catch {
            say(error)
        }
        reload()
    }

    /// Deletes at once every chat whose Undo is still offered (the app goes
    /// to the background: what was deleted is deleted).
    public func deletePending() async {
        for id in Array(deleting.keys) {
            deleting[id]?.cancel()
            await deleteNow(id)
        }
    }

    /// The chats whose title, questions or answers hold `words`; in the
    /// archive when `archived` (empty words: the whole archive).
    public func search(_ words: String, archived: Bool = false) async -> [CopilotFound] {
        do { return try await core.search(words: words, archived: archived) } catch {
            say(error)
            return []
        }
    }

    /// Makes a folder.
    public func addFolder(_ name: String) async {
        let n = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !n.isEmpty else { return }
        do { folders = try await core.addFolder(name: n) } catch { say(error) }
    }

    /// Renames a folder.
    public func renameFolder(_ id: Int64, to name: String) async {
        let n = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !n.isEmpty else { return }
        do { folders = try await core.renameFolder(id: id, name: n) } catch { say(error) }
    }

    /// Deletes a folder; its chats stay, in no folder.
    public func removeFolder(_ id: Int64) async {
        do {
            folders = try await core.removeFolder(id: id)
            reload()
        } catch { say(error) }
    }

    /// Makes a folder a project, or changes one: instructions and files
    /// (ids of Files) every chat in it is given.
    public func setProject(_ id: Int64, instructions: String, files: [Int64]) async -> Bool {
        do {
            folders = try await core.setProject(id: id, instructions: instructions, files: files)
            return true
        } catch {
            say(error)
            return false
        }
    }

    /// A chat someone shared by link (its token), read only.
    public func shared(_ token: String) async -> CopilotShared? {
        do { return try await core.shared(token: token) } catch {
            say(error)
            return nil
        }
    }
}

/// A search snippet's words, the match apart: Hearth marks it
/// `<<like this>>`.
public enum CopilotSnippet {
    /// The snippet as runs of text, each marked or not.
    public static func runs(_ s: String) -> [(text: String, marked: Bool)] {
        var out: [(String, Bool)] = []
        var rest = Substring(s)
        while let open = rest.range(of: "<<"), let close = rest.range(of: ">>", range: open.upperBound..<rest.endIndex) {
            if open.lowerBound > rest.startIndex { out.append((String(rest[..<open.lowerBound]), false)) }
            out.append((String(rest[open.upperBound..<close.lowerBound]), true))
            rest = rest[close.upperBound...]
        }
        if !rest.isEmpty { out.append((String(rest), false)) }
        return out
    }
}
