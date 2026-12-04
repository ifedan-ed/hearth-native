// What Notes hands the system's search (Spotlight on Apple): every note's
// title, first words and change date, from the device's store only (the
// core's lists, never a fetch), kept in step as the lists change; removed
// when a note is deleted, and all at once at sign-out and wipe.

import Foundation
import HearthCore

/// The system's search index for notes (the app's is CoreSpotlight).
@MainActor
public protocol NotesIndexer: AnyObject {
    /// Adds or replaces these notes.
    func index(_ rows: [NoteRow])
    /// Removes notes by id.
    func remove(_ ids: [String])
    /// Removes every note (sign-out, wipe).
    func removeAll()
}

/// Keeps an indexer in step with the device's notes: only what changed
/// since the last pass is handed over.
@MainActor
final class NotesIndexSync {
    /// How many rows are read from the store at a time.
    static let page: UInt32 = 500
    private let indexer: NotesIndexer
    /// What the index holds: each note's last change.
    private var held: [String: Int64] = [:]

    init(indexer: NotesIndexer) {
        self.indexer = indexer
    }

    /// Reads every note from the store and hands over the new and changed
    /// ones, and the ids gone.
    func pass(core: any HearthProtocol, nowMs: Int64, offset: Int32) {
        var seen: [String: Int64] = [:]
        var changed: [NoteRow] = []
        var at: UInt32 = 0
        while true {
            guard let rows = try? core.notesList(scope: .all, limit: Self.page, offset: at, nowMs: nowMs, utcOffsetMin: offset),
                  !rows.isEmpty else { break }
            for r in rows {
                seen[r.id] = r.updatedMs
                if held[r.id] != r.updatedMs { changed.append(r) }
            }
            at += UInt32(rows.count)
            if rows.count < Int(Self.page) { break }
        }
        let gone = held.keys.filter { seen[$0] == nil }
        if !changed.isEmpty { indexer.index(changed) }
        if !gone.isEmpty { indexer.remove(gone.sorted()) }
        held = seen
    }

    /// A note deleted here: out of the index at once.
    func removed(_ id: String) {
        held[id] = nil
        indexer.remove([id])
    }

    /// Everything out (sign-out, wipe).
    func clear() {
        held = [:]
        indexer.removeAll()
    }
}
