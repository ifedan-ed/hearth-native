// Hearth's approval page for connecting the device, in the system's own
// browser sheet (ASWebAuthenticationSession): the person's saved passwords
// and passkeys are there, and the page is never a web view of the app.

import AuthenticationServices
import HearthKit

@MainActor
final class SystemBrowser: NSObject, BrowserPresenter {
    private var session: ASWebAuthenticationSession?
    private var ended: Ended?

    func present(_ url: URL) {
        let ended = Ended()
        // The grant is decided by polling, not by a redirect back: the
        // callback scheme only gives the session its required form.
        // AuthenticationServices calls the handler on its own queue: it must
        // not be the main actor's (Swift 6 checks, and stops the app).
        let session = ASWebAuthenticationSession(url: url, callback: .customScheme("hearth")) { @Sendable _, _ in
            ended.set()
        }
        // Ephemeral: no "wants to use ... to sign in" question first (it
        // misleads here, as nothing signs in to the app, and on the Mac it
        // stayed on screen after the grant was decided). Passkeys and saved
        // passwords still fill in on Hearth's page; the person signs in
        // there for this one approval.
        session.prefersEphemeralWebBrowserSession = true
        session.presentationContextProvider = self
        session.start()
        self.session = session
        self.ended = ended
    }

    /// Closes the sheet. A cancel while the sheet is still being presented
    /// is ignored (Safari's view service can take seconds to start), so it
    /// is repeated until the session reports that it ended.
    func dismiss() {
        guard let session, let ended else { return }
        self.session = nil
        self.ended = nil
        Task {
            for _ in 0..<10 where !ended.value {
                session.cancel()
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }
}

/// Set once by the session's handler, from any thread.
private final class Ended: @unchecked Sendable {
    // Guards `ended`: the handler runs on AuthenticationServices' queue.
    private let lock = NSLock()
    private var ended = false

    var value: Bool { lock.withLock { ended } }
    func set() { lock.withLock { ended = true } }
}

extension SystemBrowser: ASWebAuthenticationPresentationContextProviding {
    nonisolated func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        MainActor.assumeIsolated { Anchor.window() }
    }
}
