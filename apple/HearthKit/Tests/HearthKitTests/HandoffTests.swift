// The app handoff's links (AppHandoff), and the whole handoff over two
// real cores against the stand-in: Hearth's code signs Talk in with a
// session of its own; Talk's sign-out leaves Hearth signed in; Hearth's
// sign-out ends Talk's.

import Foundation
import HearthCore
import Testing
@testable import HearthKit

struct AppHandoffLinkTests {
    @Test func onlyTalksRequestIsAHandoff() {
        #expect(AppHandoff.isRequest(AppHandoff.request))
        #expect(!AppHandoff.isRequest(URL(string: "hearth:///handoff?client=other")!))
        #expect(!AppHandoff.isRequest(URL(string: "hearth:///files/all/Docs")!))
        #expect(!AppHandoff.isRequest(URL(string: "https://hearth.test/handoff?client=talk")!))
    }

    @Test func talkReadsTheCodeOfHearthsAnswer() {
        #expect(AppHandoff.code(in: URL(string: "hearthtalk://handoff?code=ab12")!) == "ab12")
        #expect(AppHandoff.code(in: URL(string: "hearthtalk://handoff?code=")!) == nil)
        #expect(AppHandoff.code(in: URL(string: "hearthtalk://other?code=ab12")!) == nil)
        #expect(AppHandoff.code(in: URL(string: "hearth://handoff?code=ab12")!) == nil)
    }
}

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct AppHandoffStandinTests {
    @Test func hearthSignsTalkInAndItsSignOutEndsBoth() async throws {
        let (hearth, _) = try makeCore(MemorySecrets())
        let hearthSession = SessionModel(core: hearth)
        hearthSession.signIn.login = "demo"
        hearthSession.signIn.password = "demo"
        await hearthSession.signIn.submitCredentials()
        #expect(hearthSession.account != nil)

        let talkSecrets = MemorySecrets()
        let talkEvents = CoreEvents()
        let (talkCore, _) = try makeCore(talkSecrets, events: talkEvents)
        let talk = SessionModel(core: talkCore)
        let returned = try await AppHandoff.allow(core: hearth)
        await talk.signIn.handoff(code: try #require(AppHandoff.code(in: returned)))
        #expect(talk.account?.username == "demo" && !talkSecrets.all.isEmpty)

        // Talk's sign-out leaves Hearth signed in.
        await talk.signOut()
        await hearthSession.refreshAccount()
        #expect(hearthSession.account != nil)

        // Signed in again by Hearth; Hearth's sign-out ends Talk's session.
        await talk.signIn.handoff(code: try #require(AppHandoff.code(in: try await AppHandoff.allow(core: hearth))))
        #expect(talk.account != nil)
        await hearthSession.signOut()
        await talk.refreshAccount()
        let run = Task { for await e in talkEvents.stream { talk.handle(e) } }
        defer { run.cancel() }
        try await until { talk.account == nil }
    }
}
