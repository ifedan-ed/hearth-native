// The app handoff's links and Talk's rule for an answer (AppHandoff,
// HandoffWait), and the handoff over two real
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

    /// The link that returns to Talk carries nothing: a scheme can be
    /// claimed by any app, so the code travels in the Keychain group the
    /// two apps share (the apps' HandoffBox), never in a link.
    @Test func theLinkBackToTalkCarriesNothing() {
        let back = AppHandoff.returned
        #expect(back.absoluteString == "hearthtalk://handoff")
        #expect(back.query == nil && back.fragment == nil)
        #expect(AppHandoff.isReturn(back))
        #expect(!AppHandoff.isReturn(URL(string: "hearthtalk://other")!))
        #expect(!AppHandoff.isReturn(URL(string: "hearth://handoff")!))
    }

    /// The answer keeps its three parts through the box's encoding.
    @Test func anAnswerIsKeptWhole() throws {
        let answer = AppHandoff.Answer(code: "ab12", server: "https://hearth.test", nonce: "n1")
        #expect(try JSONDecoder().decode(AppHandoff.Answer.self, from: JSONEncoder().encode(answer)) == answer)
    }
}

/// Talk acts on an answer only as the reply to its own request, signed out
/// (HandoffWait): a link made by anyone else changes nothing.
@MainActor
struct HandoffWaitTests {
    private let t0 = Date(timeIntervalSince1970: 1_800_000_000)

    /// The answer Hearth's app would leave for the request `asked`.
    private func answer(to asked: URL, server: String = "https://hearth.test") throws -> AppHandoff.Answer {
        AppHandoff.Answer(code: "ab12", server: server, nonce: try #require(AppHandoff.requestNonce(in: asked)))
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
        let crafted = AppHandoff.Answer(code: "x", server: "https://evil.example", nonce: "guess")
        #expect(wait.take(nil, signedIn: false, now: t0) == nil, "nothing in the box")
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

    @Test func theServerIsReadAsTheServerFieldReadsOne() throws {
        let wait = HandoffWait()
        let typed = try answer(to: wait.ask(now: t0), server: "https://Hearth.Test/files/")
        #expect(wait.take(typed, signedIn: false, now: t0 + 1)?.server == "https://hearth.test")
        let none = try answer(to: wait.ask(now: t0), server: "not an address")
        #expect(wait.take(none, signedIn: false, now: t0 + 1) == nil)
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
        await talk.signIn.handoff(code: returned.code)
        #expect(talk.account?.username == "demo" && !talkSecrets.all.isEmpty)

        // Talk's sign-out leaves Hearth signed in.
        await talk.signOut()
        await hearthSession.refreshAccount()
        #expect(hearthSession.account != nil)

        // A code works once.
        let code = try await AppHandoff.allow(core: hearth, server: standin!, nonce: "n1").code
        await talk.signIn.handoff(code: code)
        #expect(talk.account != nil)
        let (other, _) = try makeCore(MemorySecrets())
        let again = SessionModel(core: other)
        await again.signIn.handoff(code: code)
        #expect(again.account == nil && again.signIn.error != nil)
    }
}
