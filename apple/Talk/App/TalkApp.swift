// Hearth Talk: chats and calls in an app of its own (docs/plans/
// native-everything.md, section 1), over the same core. It shares no
// group with Hearth: one sign-in for both comes from Hearth's app handoff
// (AppHandoff), whose answer also brings Hearth's server. The answer
// comes through a Keychain group only the two apps hold (HandoffBox),
// and is taken only as the reply to a request Talk has just made while
// signed out (HandoffWait): a link never changes the server.

import HearthCore
import HearthKit
import Intents
import SwiftUI
import TalkKit

@main
struct TalkApp: App {
    /// UIKit's side: the alert token and the notifications of new messages.
    @UIApplicationDelegateAdaptor(ChatPushes.self) private var pushes
    @State private var startup = TalkStartup.start()
    /// Hearth's handoff code, kept across a start over the server it came
    /// with, then exchanged for Talk's session.
    @State private var handoffCode: String?
    /// The handoff request Talk has open, if any (memory only).
    @State private var handoffWait = HandoffWait()
    /// A meeting opened from its link, over whatever is on the screen.
    @State private var meeting: MeetingLink?
    @Environment(\.scenePhase) private var phase
    @Environment(\.openURL) private var openURL

    /// Joins the meeting `url` names (https://<Hearth>/meet/<token>), as
    /// oneself on Talk's own server, else as a guest: false when the link
    /// is not a meeting's.
    private func join(_ url: URL) -> Bool {
        var mine: (core: Hearth, origin: URL)?
        if case .ready(let ready) = startup, ready.app.session.account != nil { mine = (ready.core, ready.origin) }
        guard let link = MeetingLink.open(url, signedIn: mine) else { return false }
        meeting = link
        return true
    }

    private func callBack(_ activity: NSUserActivity) {
        guard case .ready(let ready) = startup, let intent = activity.interaction?.intent as? INStartCallIntent,
              let handle = intent.contacts?.first?.personHandle?.value else { return }
        ready.calls.callBack(handle, video: intent.callCapability == .videoCall, app: ready.app)
    }

    var body: some Scene {
        WindowGroup {
            Group {
                switch startup {
                case .ready(let ready):
                    TalkRootView(origin: ready.origin, handoffWait: handoffWait)
                        .environment(\.hearthOrigin, ready.origin)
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
                            case .active:
                                NewestChatsMenu.refresh()
                                ChatPushes.clearShares()
                                Task { await ready.app.cameToFront() }
                            case .background: ready.app.wentBehind()
                            default: break
                            }
                        }
                case .server:
                    ServerView(title: "Hearth Talk", handoff: HandoffOffer.whenHearthIsHere(wait: handoffWait) { openURL($0) }) {
                        startup = TalkStartup.start()
                    }
                case .failed(let message):
                    ContentUnavailableView("Hearth Talk cannot start", image: "ic_error", description: Text(message))
                }
            }
            .modifier(TurnsWhenOpen())
            // Hearth's app answered the handoff Talk asked for: its server is
            // kept (the app starts again over it when it is another), then
            // its code signs Talk in. Signed in, or with no request of
            // Talk's own waiting, a link does nothing.
            .fullScreenCover(item: $meeting) { link in
                MeetingView(model: link.model, stage: link.media) { meeting = nil }
            }
            // A meeting's link tapped in a message joins it as one opened
            // from outside does (the system never hands an app its own
            // universal links).
            .environment(\.joinMeeting, { url in join(url) })
            // The phone's Recents: Call back.
            .onContinueUserActivity("INStartCallIntent") { callBack($0) }
            .onContinueUserActivity("INStartAudioCallIntent") { callBack($0) }
            .onContinueUserActivity("INStartVideoCallIntent") { callBack($0) }
            .onOpenURL { url in
                // A chat's link: from the Hearth app (its "Call from"
                // notification, a link in a page). A call going on there is
                // offered at the chat's top; a link never joins by itself.
                if url.scheme == AppHandoff.talkScheme, let room = TalkAppModel.chat(in: url) {
                    if case .ready(let ready) = startup, ready.app.session.account != nil { ready.app.askedChat = room }
                    return
                }
                if url.scheme == "https" || url.scheme == "http" {
                    _ = join(url)
                    return
                }
                let signedIn: Bool
                switch startup {
                case .ready(let ready): signedIn = ready.app.session.account != nil
                case .server: signedIn = false
                case .failed: return
                }
                // The link only says "look": the answer is in the Keychain
                // group the two apps share, and is removed as it is read.
                guard AppHandoff.isReturn(url), let answer = handoffWait.take(HandoffBox.take(), signedIn: signedIn) else { return }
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
