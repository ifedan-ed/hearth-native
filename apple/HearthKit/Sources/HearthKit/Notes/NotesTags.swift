// Tags in Notes, as Hearth's web has them: every tag with its number of
// pages, a tag's pages as a list like any other (NotesScope.tag), a tag
// renamed on every page, and the tags of an open note put on and taken
// off. What is a tag, and which are offered, the core says; it keeps the
// changes made without Hearth and sends them later. A rename needs Hearth.

import Foundation
import HearthCore

extension NotesModel {
    /// The tags again from the device, set only when they changed (as the
    /// notebooks are).
    func reloadTags() {
        let read = (try? core.notesTags()) ?? tags
        if read != tags { tags = read }
    }

    /// A list came on screen: a tag's pages are asked of Hearth, then the
    /// rest unless its answer is fresh.
    public func listOpened(_ scope: NotesScope) async {
        await loadTag(of: scope)
        await refreshIfStale()
    }

    /// The list was pulled down: everything is asked again.
    public func listPulled(_ scope: NotesScope) async {
        await refresh()
        await loadTag(of: scope)
    }

    /// Brings a tag's pages from Hearth. Without Hearth the pages last
    /// known stand; that some are missing is said.
    private func loadTag(of scope: NotesScope) async {
        guard case .tag(let tag) = scope else { return }
        loadingTag = true
        defer { loadingTag = false }
        do {
            try await core.notesLoadTag(tag: tag)
            if self.scope == scope { reload() }
        } catch CoreError.Offline where self.scope == scope && count >= count(of: scope) {
            return
        } catch {
            failed(CoreErrors.message(error))
        }
    }

    /// What renaming a tag to `name` would touch: its pages, and the tag
    /// of that name it would become one with.
    public func renaming(_ tag: String, to name: String) -> String {
        let line = "On \(Self.pages(count(of: .tag(tag))))"
        guard let other = try? core.notesTagJoined(from: tag, to: name) else { return line }
        return line + ". #\(other.tag) is already on \(Self.pages(Int(other.count))): they become one tag"
    }

    /// Renames a tag, and those under it, on every page the person may
    /// change; a list of it shows the new name. What was done, or Hearth's
    /// refusal, is said once.
    public func rename(tag: String, to name: String) async {
        do {
            let done = try await core.notesRenameTag(from: tag, to: name)
            renamedTags[done.tag.lowercased()] = nil
            if done.tag.lowercased() != tag.lowercased() { renamedTags[tag.lowercased()] = done.tag }
            let changed = "\(Self.pages(Int(done.changed))) changed"
            notice = done.skipped == 0 ? changed : "\(changed), \(Self.pages(Int(done.skipped))) kept #\(tag)"
        } catch {
            failed(CoreErrors.message(error))
        }
        show(scope)
        reload()
    }

    /// Puts a tag, as typed, on an open note.
    public func add(tag typed: String, to note: NoteSession) async {
        do {
            try note.add(tag: typed)
            try await note.sendTags()
        } catch {
            failed(CoreErrors.message(error))
        }
    }

    /// Sends a tag taken off an open note (``NoteSession/remove(tag:)``);
    /// one Hearth refused is back, and why is said.
    public func sendTags(of note: NoteSession) async {
        do {
            try await note.sendTags()
        } catch {
            failed(CoreErrors.message(error))
        }
    }

    /// "1 page", "12 pages".
    static func pages(_ n: Int) -> String { n == 1 ? "1 page" : "\(n) pages" }
}
