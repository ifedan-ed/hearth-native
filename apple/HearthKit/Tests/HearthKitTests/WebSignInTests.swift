// Signing in on the server's own page: when the app asks for the passkey
// itself and when the page does, and the whole way against the stand-in, a
// server that is not one of the app's domains.

import Foundation
import HearthCore
@testable import HearthKit
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

@MainActor
private final class Prompt: PasskeyAuthorizer {
    var asked = 0
    var fails: (any Error)?
    func assertion(for challenge: PasskeyChallenge) async throws -> PasskeyAssertion {
        asked += 1
        if let fails { throw fails }
        return PasskeyAssertion(credentialID: Data([1]), clientDataJSON: Data(), authenticatorData: Data(), signature: Data(), userHandle: nil)
    }
}

/// The browser sheet as the test plays it: `follow` reads the page and says
/// where its link goes.
@MainActor
private final class Page: PagePresenter {
    var opened: [URL] = []
    var schemes: [String] = []
    let follow: (URL) async throws -> URL
    init(_ follow: @escaping (URL) async throws -> URL) { self.follow = follow }
    func answer(from page: URL, scheme: String) async throws -> URL {
        opened.append(page)
        schemes.append(scheme)
        return try await follow(page)
    }
}

private struct Broken: Error {}

@MainActor
struct WebSignInTests {
    private let back = URL(string: "hearth://signin?code=c")!
    private let onPage = PasskeyWays(native: false, web: WebSignIn(passkeys: true, sso: nil))
    private let both = PasskeyWays(native: true, web: WebSignIn(passkeys: true, sso: nil))

    @Test func offeredWhereEitherWayIs() {
        #expect(onPage.offered && both.offered)
        #expect(PasskeyWays(native: true, web: nil).offered)
        #expect(!PasskeyWays(native: false, web: nil).offered)
        #expect(!PasskeyWays(native: false, web: WebSignIn(passkeys: false, sso: "Acme")).offered)
    }

    @Test func anotherServersPasskeyIsAskedForOnItsPage() async {
        let core = FakeCore()
        core.webSignInAnswer = .signedIn(account: account())
        let prompt = Prompt(), page = Page { _ in back }
        let done = Box<Account?>(nil)
        let m = SignInModel(core: core) { done.value = $0 }
        await m.passkey(using: prompt, ways: onPage, app: .talk, page: page)
        #expect(prompt.asked == 0 && page.schemes == ["hearthtalk"])
        #expect(core.calls == ["page talk", "page answer hearth://signin?code=c"])
        #expect(done.value?.username == "ada" && !m.busy)
    }

    @Test func theAppsOwnDomainsAreAskedForByTheApp() async {
        let core = FakeCore()
        core.signInAnswer = .success(.signedIn(account: account()))
        let page = Page { _ in back }
        let m = SignInModel(core: core) { _ in }
        m.onPageSignIn = { _ in Issue.record("the app asked itself") }
        await m.passkey(using: Prompt(), ways: both, app: .hearth, page: page)
        #expect(core.calls == ["passkey", "passkey answer p1"] && page.opened.isEmpty)
    }

    @Test func aPromptThatCannotAskOpensThePageAndAClosedOneDoesNot() async {
        let core = FakeCore()
        let prompt = Prompt(), page = Page { _ in throw CancellationError() }
        let m = SignInModel(core: core) { _ in }
        prompt.fails = Broken()
        await m.passkey(using: prompt, ways: both, app: .hearth, page: page)
        #expect(page.opened.count == 1 && m.error == nil)
        prompt.fails = CancellationError()
        await m.passkey(using: prompt, ways: both, app: .hearth, page: page)
        #expect(page.opened.count == 1 && m.error == nil)
        // An older server has no page: the prompt's failure is said.
        prompt.fails = Broken()
        await m.passkey(using: prompt, ways: PasskeyWays(native: true, web: nil), app: .hearth, page: page)
        #expect(page.opened.count == 1 && m.error != nil)
    }

    @Test func cancelOnThePageLeavesTheForm() async {
        let core = FakeCore()
        let m = SignInModel(core: core) { _ in Issue.record("signed in") }
        await m.webSignIn(app: .hearth, page: Page { _ in back })
        #expect(m.error == nil && !m.busy && m.stage == .credentials)
    }
}

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct WebSignInStandinTests {
    @Test func aServersOwnPageSignsIn() async throws {
        let offers = await ServerCheck.offers(standin!)
        #expect(offers.web == WebSignIn(passkeys: true, sso: nil))
        let (core, _) = try makeCore(MemorySecrets())
        let session = SessionModel(core: core)
        let told = Box<String?>(nil)
        session.onPageSignIn = { told.value = $0.signedInAs }
        // The page's own link, as the browser follows it.
        let page = Page { address in
            let (html, _) = try await URLSession.shared.data(from: address)
            let text = String(decoding: html, as: UTF8.self)
            let from = try #require(text.range(of: "<a id=allow href=\"")?.upperBound)
            let to = try #require(text[from...].firstIndex(of: "\""))
            return try #require(URL(string: text[from..<to].replacingOccurrences(of: "&amp;", with: "&")))
        }
        await session.signIn.passkey(using: Prompt(), ways: PasskeyWays(native: false, web: offers.web), app: .hearth, page: page)
        #expect(session.signIn.error == nil && session.account?.username == "demo")
        #expect(told.value == "Signed in as Demo Person (demo)")
        #expect(page.opened.first?.absoluteString.hasPrefix(standin! + "/connect/app/") == true)
    }
}
