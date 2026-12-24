// A viewer over the app that holds nothing to save (a file in Quick Look,
// a book in the reader) closes for what is asked from outside: a link, a
// shortcut, the widget's buttons. Without it the note or the folder asked
// for opened underneath, where nobody saw it. iPhone and iPad only: the
// Mac's Quick Look is a window of its own.

#if os(iOS)
import HearthKit
import SwiftUI

/// Tells the app model while a viewer covers the app, and closes it when
/// a link waits (AppModel.screenOver, leaveAsked).
struct StepsAside: ViewModifier {
    /// Whether the viewer is up.
    let shown: Bool
    /// Closes the viewer.
    let close: @MainActor () -> Void
    @Environment(AppModel.self) private var app
    /// This showing of the viewer; each has its own, so that a late end of
    /// one never counts for the next.
    @State private var showing: UUID?

    func body(content: Content) -> some View {
        content
            .onChange(of: shown, initial: true) {
                if shown {
                    let id = UUID()
                    showing = id
                    app.screenOver(id, active: true)
                } else if let id = showing {
                    showing = nil
                    // Once its cover has slid away: the system shows one
                    // such screen at a time.
                    Task {
                        try? await Task.sleep(for: .milliseconds(600))
                        app.screenOver(id, active: false)
                    }
                }
            }
            .onChange(of: app.leaveAsked) {
                guard app.leaveAsked, shown else { return }
                app.leaveTaken()
                close()
            }
            // The shell went with the viewer up (an iPad window made
            // narrow): no link is left waiting for it.
            .onDisappear {
                guard let id = showing else { return }
                showing = nil
                app.screenOver(id, active: false)
            }
    }
}
#endif
