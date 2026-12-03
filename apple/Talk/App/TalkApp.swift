// Hearth Talk: chats and calls in an app of its own (docs/plans/
// native-everything.md, section 1), over the same core. It shares no
// group with Hearth: one sign-in for both comes from Hearth's app handoff
// (AppHandoff), whose answer also brings Hearth's server.

import HearthKit
import SwiftUI
import TalkKit

@main
struct TalkApp: App {
    @State private var startup = TalkStartup.start()
    /// Hearth's handoff code, kept across a start over the server it came
    /// with, then exchanged for Talk's session.
    @State private var handoffCode: String?
    @Environment(\.scenePhase) private var phase
    @Environment(\.openURL) private var openURL

    var body: some Scene {
        WindowGroup {
            Group {
                switch startup {
                case .ready(let ready):
                    TalkRootView(origin: ready.origin, push: ready.push)
                        .environment(ready.app)
                        .environment(\.calls, ready.calls)
                        .environment(\.photoSource, ready.photos)
                        .environment(\.restart, Restart { startup = TalkStartup.start() })
                        .task { await ready.app.run() }
                        // A code waiting for this start: Talk's own session.
                        .task(id: handoffCode) {
                            guard let code = handoffCode else { return }
                            handoffCode = nil
                            if ready.app.session.account == nil { await ready.app.session.signIn.handoff(code: code) }
                        }
                        // In front: Talk's live stream, and the account read
                        // again; behind, push takes over.
                        .onChange(of: phase, initial: true) {
                            switch phase {
                            case .active: Task { await ready.app.cameToFront() }
                            case .background: ready.app.wentBehind()
                            default: break
                            }
                        }
                case .server:
                    ServerView(title: "Hearth Talk", handoff: HandoffOffer.whenHearthIsHere { openURL($0) }) {
                        startup = TalkStartup.start()
                    }
                case .failed(let message):
                    ContentUnavailableView("Hearth Talk cannot start", image: "ic_error", description: Text(message))
                }
            }
            // Hearth's app answered the handoff: its server is kept (the app
            // starts again over it when it is another), then its code signs
            // Talk in.
            .onOpenURL { url in
                guard let answer = AppHandoff.answer(in: url) else { return }
                if case .ready(let ready) = startup, ServerAddress.origin(ready.origin.absoluteString) == answer.server {
                    handoffCode = answer.code
                    return
                }
                do {
                    try LaunchSettings.choose(server: answer.server)
                } catch {
                    return
                }
                startup = TalkStartup.start()
                handoffCode = answer.code
            }
        }
    }
}
