// The session both apps share: signed out or signed in, sign-in's steps,
// and the session's end. Hearth's AppModel and Hearth Talk's TalkAppModel
// each hold one and add their own places on top.

import Foundation
import HearthCore
import Observation

/// Signed out or signed in, over the core. Made once per process. It never
/// signs anyone out by itself: only the core's `signed_out` (Hearth
/// answering 401), the person's own sign-out, or the other app's sign-out
/// (the shared session gone from the Keychain) do.
///
/// Hearth and Hearth Talk keep one session between them (the shared
/// Keychain group and App Group, docs/plans/native-everything.md, section
/// 0): ``recheckKept()`` lets each app follow the other's sign-in and
/// sign-out when it comes to the front.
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
    /// Told when an account signs in (`changed`: another account than the
    /// one shown, or none before) or the account is read again.
    @ObservationIgnored public var onSignedIn: @MainActor (_ account: Account, _ changed: Bool) -> Void = { _, _ in }
    /// Told when the session ends (`wiped`: Hearth wiped this device).
    @ObservationIgnored public var onSignedOut: @MainActor (_ wiped: Bool) -> Void = { _ in }
    /// Reads whether the shared session is still kept on the device (the
    /// Keychain, which the app owns); nil where nothing shares it (the
    /// tests). Read by ``cameToFront()``.
    @ObservationIgnored public var keptCheck: (@MainActor () -> Bool)?
    /// Told when the check with Hearth at start could not be made (no
    /// network): the cold start's measurement is abandoned.
    @ObservationIgnored public var onRestoreFailed: @MainActor () -> Void = {}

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
        do {
            let restored = try await core.restore()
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

    /// The app came to the front: follows the other app's sign-in or
    /// sign-out (``recheckKept(kept:)`` with ``keptCheck``'s answer).
    public func cameToFront() async {
        guard let keptCheck else { return }
        await recheckKept(kept: keptCheck())
    }

    /// The other app may have signed in or out meanwhile. `kept` says whether the shared session is still in the
    /// Keychain (read by the app, which owns the Keychain). Signed in with
    /// nothing kept: the other app signed out, so this one does too.
    /// Signed out with a session kept: the other app signed in, and this
    /// one opens over it.
    public func recheckKept(kept: Bool) async {
        switch (phase, kept) {
        case (.signedIn, false):
            await core.signOut()
            signedOut(wiped: false)
        case (.signedOut, true):
            if let a = try? core.restoreKept() {
                signedIn(a)
                await restore()
            }
        default: break
        }
    }

    /// Signs out at the person's request: Hearth ends the session, and the
    /// device's copy goes, for both apps.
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
        SignInModel(core: core) { [weak self] in self?.signedIn($0) }
    }

    private func signedIn(_ account: Account) {
        if case .signedIn(let current) = phase, current.userId == account.userId {
            phase = .signedIn(account)
            return
        }
        phase = .signedIn(account)
        onSignedIn(account, true)
    }

    private func signedOut(wiped: Bool) {
        signIn = makeSignIn()
        phase = .signedOut
        onSignedOut(wiped)
    }
}
