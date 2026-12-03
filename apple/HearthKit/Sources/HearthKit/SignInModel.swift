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
    @ObservationIgnored private let signedIn: @MainActor (Account) -> Void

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
    /// password. `authorizer` shows the platform's prompt.
    public func passkey(using authorizer: any PasskeyAuthorizer) async {
        let core = core
        switch stage {
        case .credentials:
            await step {
                let prompt = try await core.passkeyBegin()
                let answer = try await authorizer.assertion(for: PasskeyChallenge(json: prompt.requestJson))
                return try await core.passkeyFinish(id: prompt.id, credentialJson: answer.json())
            }
        case .secondFactor, .emailCode, .otherDevice:
            await step {
                let prompt = try await core.secondFactorPasskeyBegin()
                let answer = try await authorizer.assertion(for: PasskeyChallenge(json: prompt.requestJson))
                return try await core.secondFactorPasskeyFinish(credentialJson: answer.json())
            }
        }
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
            signedIn(account)
        case .secondFactor(let names):
            let methods = names.compactMap(SecondFactor.init(rawValue:))
            stage = .secondFactor(methods: methods)
            if let first = methods.first { method = first }
            code = ""
        }
    }
}
