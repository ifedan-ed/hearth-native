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
        let session = ASWebAuthenticationSession(url: url, callback: .customScheme("hearth")) { _, _ in }
        session.presentationContextProvider = self
        session.start()
        self.session = session
    }

    func dismiss() {
        session?.cancel()
        session = nil
    }
}

extension SystemBrowser: ASWebAuthenticationPresentationContextProviding {
    nonisolated func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        MainActor.assumeIsolated { Anchor.window() }
    }
}
