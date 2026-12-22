// Signing in: username or email and password, then a second factor when
// the account has one, or a passkey alone.

import Foundation
import HearthCore
import Observation

/// The sign-in screen's state and steps. The core keeps the pending
/// sign-in between the two steps; this model only holds what is typed.
@MainActor
@Observable
public final class SignInModel {
    /// Where sign-in stands.
    public enum Stage: Equatable, Sendable {
        case credentials
        /// The password was right; one of `methods` is due.
        case secondFactor(methods: [SecondFactor])
        /// A code was mailed to `address`: type it, or open the mail's link.
        case emailCode(address: String)
        /// A mailed link started on another device: its code is shown, and
        /// it signs in here only when the person says so.
        case otherDevice(address: String, code: String)
    }

    /// A second factor's kind, named as Hearth names it.
    public enum SecondFactor: String, Sendable, CaseIterable {
        case totp
        case backupCode = "backup_code"
        case passkey
    }

    public var login = ""
    public var password = ""
    public var code = ""
    /// The second factor chosen; one of the stage's methods.
    public var method: SecondFactor = .totp
    public private(set) var stage: Stage = .credentials
    /// A step is waiting for Hearth.
    public private(set) var busy = false
    /// The last step's error, in Hearth's words where it gave them.
    public private(set) var error: String?

    @ObservationIgnored private let core: any HearthProtocol
    /// The account the last step signed in, until told (pageSignInEnded).
    @ObservationIgnored private var lastSignedIn: Account?
    @ObservationIgnored private let signedIn: @MainActor (Account) -> Void
    /// Hears the account after a sign-in on the server's page, where who
    /// signed in was decided out of the app's sight: the app says who it is.
    @ObservationIgnored public var onPageSignIn: @MainActor (Account) -> Void = { _ in }

    /// `signedIn` hears the account once a step ends signed in.
    public init(core: any HearthProtocol, signedIn: @escaping @MainActor (Account) -> Void) {
        self.core = core
        self.signedIn = signedIn
    }

    public var canSubmitCredentials: Bool {
        !busy && !login.trimmingCharacters(in: .whitespaces).isEmpty && !password.isEmpty
    }

    /// The login is an address a code can be mailed to.
    public var canMailCode: Bool {
        !busy && login.contains("@")
    }

    public var canSubmitCode: Bool {
        let typed = code.contains { !$0.isWhitespace }
        if case .emailCode = stage { return !busy && typed }
        return !busy && method != .passkey && typed
    }

    /// Step one.
    public func submitCredentials() async {
        let login = login.trimmingCharacters(in: .whitespaces)
        let password = password
        await step { [core] in try await core.signIn(login: login, password: password) }
    }

    /// The code typed: a second factor's (an authenticator's or a backup
    /// code), or the mailed one.
    public func submitCode() async {
        let code = code
        if case .emailCode(let address) = stage {
            await step { [core] in try await core.emailCodeVerify(address: address, code: code) }
            return
        }
        let method: CodeMethod = method == .backupCode ? .backupCode : .totp
        await step { [core] in try await core.secondFactor(method: method, code: code) }
    }

    /// Mails a code (and its link) to the login typed as an address.
    public func mailCode() async {
        let address = login.trimmingCharacters(in: .whitespaces)
        guard !busy else { return }
        busy = true
        error = nil
        defer { busy = false }
        do {
            try await core.emailCodeStart(address: address)
            stage = .emailCode(address: address)
            code = ""
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// A mailed sign-in link opened in the app: signed in when this device
    /// asked for it, else its code is shown for "Sign in here".
    public func openLink(_ url: URL) async {
        guard !busy else { return }
        busy = true
        error = nil
        defer { busy = false }
        do {
            switch try await core.signInLink(url: url.absoluteString) {
            case .signedIn(let account): apply(.signedIn(account: account))
            case .secondFactor(let methods): apply(.secondFactor(methods: methods))
            case .otherDevice(let address, let code): stage = .otherDevice(address: address, code: code)
            }
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// "Sign in here": the other device's link, used on this one.
    public func signInHere() async {
        guard case .otherDevice(let address, let code) = stage else { return }
        await step { [core] in try await core.signInLinkHere(address: address, code: code) }
    }

    /// A passkey: alone at the first stage, as the second factor after a
    /// password. `authorizer` shows the platform's prompt where this
    /// server's domain is one of the app's; anywhere else, and when the
    /// platform cannot ask after all, `page` shows the server's own page,
    /// where the whole sign-in is done. A person who closes the prompt has
    /// answered: no page follows.
    public func passkey(using authorizer: any PasskeyAuthorizer, ways: PasskeyWays, app: WebSignInApp,
                        page: any PagePresenter) async {
        let core = core
        let alone = stage == .credentials
        let onPage = ways.web?.passkeys == true
        var byPage = false
        await step {
            // An older server has no page: asked by the app or not at all.
            if ways.native || !onPage {
                let prompt = try await (alone ? core.passkeyBegin() : core.secondFactorPasskeyBegin())
                do {
                    let answer = try await authorizer.assertion(for: PasskeyChallenge(json: prompt.requestJson)).json()
                    return try await (alone ? core.passkeyFinish(id: prompt.id, credentialJson: answer)
                        : core.secondFactorPasskeyFinish(credentialJson: answer))
                } catch let error where !onPage || error is CancellationError || error is CoreError {
                    throw error
                } catch {
                    // The platform could not ask: the page can.
                }
            }
            byPage = true
            return try await Self.signIn(on: page, core: core, app: app)
        }
        if byPage { pageSignInEnded() }
    }

    /// Signs in on the server's own page, in any way it has (the
    /// organisation's sign-in among them).
    public func webSignIn(app: WebSignInApp, page: any PagePresenter) async {
        let core = core
        await step { try await Self.signIn(on: page, core: core, app: app) }
        pageSignInEnded()
    }

    /// After a step on the page: tells who signed in, if someone did.
    private func pageSignInEnded() {
        guard let account = lastSignedIn else { return }
        lastSignedIn = nil
        onPageSignIn(account)
    }

    private static func signIn(on page: any PagePresenter, core: any HearthProtocol, app: WebSignInApp) async throws -> SignInStep {
        guard let address = URL(string: try await core.webSignInBegin(client: app.client)) else { throw CancellationError() }
        let answer = try await page.answer(from: address, scheme: app.scheme)
        // None: Cancel was pressed on the page.
        guard let step = try await core.webSignInFinish(answer: answer.absoluteString) else { throw CancellationError() }
        return step
    }

    /// Hearth Talk: the code Hearth's app handed over (the app handoff),
    /// exchanged for a session of Talk's own.
    public func handoff(code: String) async {
        await step { [core] in try await core.signInHandoff(code: code) }
    }

    /// Back to the first stage; the core forgets the pending sign-in.
    public func cancel() {
        core.cancelSignIn()
        stage = .credentials
        password = ""
        code = ""
        error = nil
    }

    /// Runs one step: one at a time, its error shown in place. A dismissed
    /// passkey prompt is no error.
    private func step(_ run: () async throws -> SignInStep) async {
        guard !busy else { return }
        busy = true
        error = nil
        lastSignedIn = nil
        defer { busy = false }
        do {
            apply(try await run())
        } catch is CancellationError {
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    private func apply(_ step: SignInStep) {
        switch step {
        case .signedIn(let account):
            password = ""
            code = ""
            lastSignedIn = account
            signedIn(account)
        case .secondFactor(let names):
            let methods = names.compactMap(SecondFactor.init(rawValue:))
            stage = .secondFactor(methods: methods)
            if let first = methods.first { method = first }
            code = ""
        }
    }
}
