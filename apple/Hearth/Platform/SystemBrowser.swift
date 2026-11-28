// Hearth's approval page for connecting the device, in the system's own
// browser sheet (ASWebAuthenticationSession): the person's saved passwords
// and passkeys are there, and the page is never a web view of the app.

import AuthenticationServices
import HearthKit

@MainActor
final class SystemBrowser: NSObject, BrowserPresenter {
    private var session: ASWebAuthenticationSession?

    func present(_ url: URL) {
        // The grant is decided by polling, not by a redirect back: the
        // callback scheme only gives the session its required form.
        // AuthenticationServices calls the handler on its own queue: it must
        // not be the main actor's (Swift 6 checks, and stops the app).
        let session = ASWebAuthenticationSession(url: url, callback: .customScheme("hearth")) { @Sendable _, _ in }
        // Ephemeral: no "wants to use ... to sign in" question first (it
        // misleads here, as nothing signs in to the app, and on the Mac it
        // stayed on screen after the grant was decided). Passkeys and saved
        // passwords still fill in on Hearth's page; the person signs in
        // there for this one approval.
        session.prefersEphemeralWebBrowserSession = true
        session.presentationContextProvider = self
        session.start()
        self.session = session
    }

    func dismiss() {
        guard let session else { return }
        session.cancel()
        self.session = nil
        // A cancel while the sheet is still being presented is ignored (a
        // grant decided within a second left it up): cancel once more when
        // the presentation has settled.
        Task {
            try? await Task.sleep(for: .seconds(1))
            session.cancel()
        }
    }
}

extension SystemBrowser: ASWebAuthenticationPresentationContextProviding {
    nonisolated func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        MainActor.assumeIsolated { Anchor.window() }
    }
}
