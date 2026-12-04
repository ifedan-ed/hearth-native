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
        #expect(AppHandoff.requestNonce(in: AppHandoff.request(nonce: "n1")) == "n1")
        #expect(AppHandoff.request(nonce: "n1").absoluteString == "hearth:///handoff?client=talk&nonce=n1")
        #expect(AppHandoff.requestNonce(in: URL(string: "hearth:///handoff?client=other&nonce=n1")!) == nil)
        #expect(AppHandoff.requestNonce(in: URL(string: "hearth:///handoff?client=talk")!) == nil)
        #expect(AppHandoff.requestNonce(in: URL(string: "hearth:///files/all/Docs")!) == nil)
        #expect(AppHandoff.requestNonce(in: URL(string: "https://hearth.test/handoff?client=talk&nonce=n1")!) == nil)
    }

    @Test func talkReadsTheCodeServerAndNonceOfHearthsAnswer() {
        let ok = URL(string: "hearthtalk://handoff?code=ab12&server=https://hearth.test&nonce=n1")!
        #expect(AppHandoff.answer(in: ok) == AppHandoff.Answer(code: "ab12", server: "https://hearth.test", nonce: "n1"))
        #expect(AppHandoff.answer(in: URL(string: "hearthtalk://handoff?code=&server=https://hearth.test&nonce=n1")!) == nil)
        #expect(AppHandoff.answer(in: URL(string: "hearthtalk://handoff?code=ab12&nonce=n1")!) == nil)
        #expect(AppHandoff.answer(in: URL(string: "hearthtalk://handoff?code=ab12&server=https://hearth.test")!) == nil)
        #expect(AppHandoff.answer(in: URL(string: "hearthtalk://other?code=ab12&server=https://hearth.test&nonce=n1")!) == nil)
        #expect(AppHandoff.answer(in: URL(string: "hearth://handoff?code=ab12&server=https://hearth.test&nonce=n1")!) == nil)
    }
}

/// Talk acts on an answer only as the reply to its own request, signed out
/// (HandoffWait): a link made by anyone else changes nothing.
@MainActor
struct HandoffWaitTests {
    private let t0 = Date(timeIntervalSince1970: 1_800_000_000)

    /// The answer Hearth's app would return to the request `asked`.
    private func answer(to asked: URL, server: String = "https://hearth.test") throws -> URL {
        let nonce = try #require(AppHandoff.requestNonce(in: asked))
        return URL(string: "hearthtalk://handoff?code=ab12&server=\(server)&nonce=\(nonce)")!
    }

    @Test func theReplyToTalksOwnRequestIsTakenOnce() throws {
        let wait = HandoffWait()
        let reply = try answer(to: wait.ask(now: t0))
        let taken = wait.take(reply, signedIn: false, now: t0 + 20)
        #expect(taken?.code == "ab12" && taken?.server == "https://hearth.test")
        #expect(wait.take(reply, signedIn: false, now: t0 + 21) == nil, "an answer is taken once")
    }

    @Test func aLinkNobodyAskedForIsRefused() {
        let wait = HandoffWait()
        let crafted = URL(string: "hearthtalk://handoff?code=x&server=https://evil.example&nonce=guess")!
        #expect(wait.take(crafted, signedIn: false, now: t0) == nil, "no request is open")
        _ = wait.ask(now: t0)
        #expect(wait.take(crafted, signedIn: false, now: t0 + 1) == nil, "not the request's nonce")
    }

    @Test func aSignedInTalkTakesNoAnswer() throws {
        let wait = HandoffWait()
        let reply = try answer(to: wait.ask(now: t0), server: "https://evil.example")
        #expect(wait.take(reply, signedIn: true, now: t0 + 1) == nil)
    }

    @Test func aLateAnswerIsRefused() throws {
        let wait = HandoffWait()
        let reply = try answer(to: wait.ask(now: t0))
        #expect(wait.take(reply, signedIn: false, now: t0 + HandoffWait.wait + 1) == nil)
        #expect(wait.take(reply, signedIn: false, now: t0 - 1) == nil)
    }

    @Test func aNewRequestReplacesTheOneBefore() throws {
        let wait = HandoffWait()
        let first = try answer(to: wait.ask(now: t0))
        let second = try answer(to: wait.ask(now: t0 + 5))
        #expect(wait.take(first, signedIn: false, now: t0 + 6) == nil)
        #expect(wait.take(second, signedIn: false, now: t0 + 6) != nil)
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
        let returned = try await AppHandoff.allow(core: hearth, server: standin!, nonce: "n1")
        await talk.signIn.handoff(code: try #require(AppHandoff.answer(in: returned)?.code))
        #expect(talk.account?.username == "demo" && !talkSecrets.all.isEmpty)

        // Talk's sign-out leaves Hearth signed in.
        await talk.signOut()
        await hearthSession.refreshAccount()
        #expect(hearthSession.account != nil)

        // A code works once.
        let returned2 = try await AppHandoff.allow(core: hearth, server: standin!, nonce: "n1")
        let code = try #require(AppHandoff.answer(in: returned2)?.code)
        await talk.signIn.handoff(code: code)
        #expect(talk.account != nil)
        let (other, _) = try makeCore(MemorySecrets())
        let again = SessionModel(core: other)
        await again.signIn.handoff(code: code)
        #expect(again.account == nil && again.signIn.error != nil)
    }
}
