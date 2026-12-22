// The session of an app: signed out or signed in, sign-in's steps, and
// the session's end. Hearth's AppModel and Hearth Talk's TalkAppModel each
// hold one (each app its own session; Talk's can be made by Hearth's app
// handoff) and add their own places on top.

import Foundation
import HearthCore
import Observation

/// Signed out or signed in, over the core. Made once per process. It never
/// signs anyone out by itself: only the core's `signed_out` (Hearth
/// answering 401: also when Hearth's own app signed out and so ended the
/// session it handed to Talk) or the person's own sign-out do.
@MainActor
@Observable
public final class SessionModel {
    public enum Phase: Equatable, Sendable {
        case signedOut
        case signedIn(Account)
    }

    public private(set) var phase: Phase
    /// The model of the sign-in screen, new after each sign-out.
    public private(set) var signIn: SignInModel
    /// Hearth needs a newer build of the app.
    public private(set) var updateRequired = false
    /// The device's store could not be opened (a bug or a full disk).
    public private(set) var storeError: String?

    @ObservationIgnored public let core: any HearthProtocol
    /// Bumped by every sign-in and sign-out: the check with Hearth at
    /// start answers for the session as it was asked, so a change made
    /// while it was asked (the core's signed_out arriving first) stands.
    @ObservationIgnored private var changes = 0
    /// Told when an account signs in (`changed`: another account than the
    /// one shown, or none before) or the account is read again.
    @ObservationIgnored public var onSignedIn: @MainActor (_ account: Account, _ changed: Bool) -> Void = { _, _ in }
    /// Told when the session ends (`wiped`: Hearth wiped this device).
    @ObservationIgnored public var onSignedOut: @MainActor (_ wiped: Bool) -> Void = { _ in }
    /// Told when the check with Hearth at start could not be made (no
    /// network): the cold start's measurement is abandoned.
    @ObservationIgnored public var onRestoreFailed: @MainActor () -> Void = {}
    /// Told who signed in on the server's own page (SignInModel).
    @ObservationIgnored public var onPageSignIn: @MainActor (Account) -> Void = { _ in }

    /// Opens signed in at once when a session is kept on the device (no
    /// network for the first frame).
    public init(core: any HearthProtocol) {
        self.core = core
        var kept: Account?
        do {
            kept = try core.restoreKept()
        } catch {
            storeError = CoreErrors.message(error)
        }
        phase = kept.map(Phase.signedIn) ?? .signedOut
        // The sign-in model calls back into this one, which needs every
        // property set first: a model with no callback stands in.
        signIn = SignInModel(core: core) { _ in }
        signIn = makeSignIn()
    }

    /// The signed-in account, if any.
    public var account: Account? {
        if case .signedIn(let a) = phase { a } else { nil }
    }

    /// Checks the kept session with Hearth (once, at start).
    public func restore() async {
        let asked = changes
        do {
            let restored = try await core.restore()
            guard changes == asked else { return }
            switch (restored.account, phase) {
            case (let a?, _): signedIn(a)
            case (nil, .signedIn): signedOut(wiped: false)
            case (nil, .signedOut): break
            }
        } catch CoreError.UpdateRequired {
            updateRequired = true
        } catch {
            // Not reachable: the kept session stays; the sign-in screen
            // says so when the person tries.
            onRestoreFailed()
        }
    }

    /// Passes on what the core reports about the session; true when the
    /// event was the session's (the caller handles the others).
    @discardableResult
    public func handle(_ event: CoreEvent) -> Bool {
        switch event {
        case .signedOut: signedOut(wiped: false)
        case .wiped: signedOut(wiped: true)
        default: return false
        }
        return true
    }

    /// Signs out at the person's request: Hearth ends the session and the
    /// device's copy goes (Talk's sign-out ends only Talk's; Hearth's also
    /// ends the session it handed to Talk).
    public func signOut() async {
        await core.signOut()
        signedOut(wiped: false)
    }

    /// Reads the account again (apps, colour).
    public func refreshAccount() async {
        guard case .signedIn = phase, let a = try? await core.refreshAccount() else { return }
        if case .signedIn = phase { phase = .signedIn(a) }
    }

    private func makeSignIn() -> SignInModel {
        let model = SignInModel(core: core) { [weak self] in self?.signedIn($0) }
        model.onPageSignIn = { [weak self] in self?.onPageSignIn($0) }
        return model
    }

    private func signedIn(_ account: Account) {
        changes += 1
        if case .signedIn(let current) = phase, current.userId == account.userId {
            phase = .signedIn(account)
            return
        }
        phase = .signedIn(account)
        onSignedIn(account, true)
    }

    private func signedOut(wiped: Bool) {
        changes += 1
        signIn = makeSignIn()
        phase = .signedOut
        onSignedOut(wiped)
    }
}
