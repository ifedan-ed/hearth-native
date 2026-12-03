// Hearth Talk: chats and calls in an app of its own (docs/plans/
// native-everything.md, section 1), over the same core and the session it
// shares with Hearth (the Keychain group and App Group).

import HearthKit
import SwiftUI
import TalkKit

@main
struct TalkApp: App {
    @State private var startup = TalkStartup.start()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            switch startup {
            case .ready(let ready):
                TalkRootView(origin: ready.origin, push: ready.push)
                    .environment(ready.app)
                    .environment(\.calls, ready.calls)
                    .environment(\.photoSource, ready.photos)
                    .environment(\.restart, Restart { startup = TalkStartup.start() })
                    .task { await ready.app.run() }
                    // In front: Talk's live stream, and Hearth's sign-in or
                    // sign-out meanwhile followed; behind, push takes over.
                    .onChange(of: phase, initial: true) {
                        switch phase {
                        case .active: Task { await ready.app.cameToFront() }
                        case .background: ready.app.wentBehind()
                        default: break
                        }
                    }
            case .server:
                ServerView(title: "Hearth Talk") { startup = TalkStartup.start() }
            case .failed(let message):
                ContentUnavailableView("Hearth Talk cannot start", image: "ic_error", description: Text(message))
            }
        }
    }
}
