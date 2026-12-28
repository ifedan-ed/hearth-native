// The change from a phone's tabs to the wide screen's sidebar or back (a
// foldable iPhone opened or closed): the screens of the one are taken down
// and the other's put up at the same place (ShellPlace). For that moment
// this holds what a screen has of its own and the next one goes on with:
// the note open, with its caret, its undo and what was just typed, and
// how far a list was scrolled.

import Foundation
import HearthKit

@MainActor
final class FrameTurn {
    static let shared = FrameTurn()

    /// The frames are changing.
    private(set) var turning = false
    /// The notes on screen, by the id they were opened with.
    private var notes: [String: Held] = [:]
    private var ending: Task<Void, Never>?

    private struct Held {
        let controller: NoteEditorController
        /// The screen that has it; nil: its screen went, none took it yet.
        var screen: UUID?
        /// It had the keyboard when the turn began.
        var typing = false
        /// Told of the end, when no screen takes it.
        let closed: () -> Void
    }

    func begin() {
        turning = true
        for id in notes.keys { notes[id]?.typing = notes[id]?.controller.editing ?? false }
        ending?.cancel()
        // Long enough for the other frame to be up on a slow device.
        ending = Task {
            try? await Task.sleep(for: .seconds(2))
            if !Task.isCancelled { end() }
        }
    }

    /// The other frame did not show the note again: it is left, as any
    /// note one goes back from.
    private func end() {
        turning = false
        for (id, held) in notes where held.screen == nil {
            notes[id] = nil
            _ = held.controller.close()
            held.closed()
        }
    }

    /// A note's screen has its editor.
    func shows(_ controller: NoteEditorController, id: String, screen: UUID, closed: @escaping () -> Void) {
        notes[id] = Held(controller: controller, screen: screen, closed: closed)
    }

    /// The editor of the note the other frame showed, for the new screen;
    /// and whether it had the keyboard.
    func take(_ id: String, screen: UUID) -> (NoteEditorController, typing: Bool)? {
        guard turning, let held = notes[id] else { return nil }
        notes[id]?.screen = screen
        return (held.controller, held.typing)
    }

    /// A note's screen goes: whether its editor is to be closed. Not while
    /// the frames change, nor once the other frame's screen has it.
    func leaves(_ id: String, screen: UUID) -> Bool {
        guard let held = notes[id] else { return true }
        guard held.screen == screen else { return false }
        if turning {
            notes[id]?.screen = nil
            return false
        }
        notes[id] = nil
        return true
    }
}
