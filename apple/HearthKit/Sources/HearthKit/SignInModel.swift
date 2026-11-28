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

    public var canSubmitCode: Bool {
        !busy && method != .passkey && code.contains { !$0.isWhitespace }
    }

    /// Step one.
    public func submitCredentials() async {
        let login = login.trimmingCharacters(in: .whitespaces)
        let password = password
        await step { [core] in try await core.signIn(login: login, password: password) }
    }

    /// Step two with the code typed (an authenticator's or a backup code).
    public func submitCode() async {
        let method: CodeMethod = method == .backupCode ? .backupCode : .totp
        let code = code
        await step { [core] in try await core.secondFactor(method: method, code: code) }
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
        case .secondFactor:
            await step {
                let prompt = try await core.secondFactorPasskeyBegin()
                let answer = try await authorizer.assertion(for: PasskeyChallenge(json: prompt.requestJson))
                return try await core.secondFactorPasskeyFinish(credentialJson: answer.json())
            }
        }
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
