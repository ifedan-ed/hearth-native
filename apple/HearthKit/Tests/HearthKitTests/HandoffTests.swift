// The app handoff's links (AppHandoff), and the handoff over two real
// cores against the stand-in: Hearth's code signs Talk in with a session
// of its own, once; Talk's sign-out leaves Hearth signed in. (Hearth's
// sign-out ending Talk's is the core's test, talk_signed_in_by_hearth, and
// the UI flow testHandoff: here it would sign out the stand-in's one demo
// session the other suites use at the same time.)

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

    @Test func talkReadsTheCodeAndServerOfHearthsAnswer() {
        let ok = URL(string: "hearthtalk://handoff?code=ab12&server=https://hearth.test")!
        #expect(AppHandoff.answer(in: ok) == AppHandoff.Answer(code: "ab12", server: "https://hearth.test"))
        #expect(AppHandoff.answer(in: URL(string: "hearthtalk://handoff?code=&server=https://hearth.test")!) == nil)
        #expect(AppHandoff.answer(in: URL(string: "hearthtalk://handoff?code=ab12")!) == nil)
        #expect(AppHandoff.answer(in: URL(string: "hearthtalk://other?code=ab12&server=https://hearth.test")!) == nil)
        #expect(AppHandoff.answer(in: URL(string: "hearth://handoff?code=ab12&server=https://hearth.test")!) == nil)
    }
}

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct AppHandoffStandinTests {
    @Test func hearthSignsTalkInOnceAndTalksSignOutIsItsOwn() async throws {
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
        let returned = try await AppHandoff.allow(core: hearth, server: standin!)
        await talk.signIn.handoff(code: try #require(AppHandoff.answer(in: returned)?.code))
        #expect(talk.account?.username == "demo" && !talkSecrets.all.isEmpty)

        // Talk's sign-out leaves Hearth signed in.
        await talk.signOut()
        await hearthSession.refreshAccount()
        #expect(hearthSession.account != nil)

        // A code works once.
        let returned2 = try await AppHandoff.allow(core: hearth, server: standin!)
        let code = try #require(AppHandoff.answer(in: returned2)?.code)
        await talk.signIn.handoff(code: code)
        #expect(talk.account != nil)
        let (other, _) = try makeCore(MemorySecrets())
        let again = SessionModel(core: other)
        await again.signIn.handoff(code: code)
        #expect(again.account == nil && again.signIn.error != nil)
    }
}
