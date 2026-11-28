// Hearth's approval page for connecting the device, in the system's own
// browser sheet (ASWebAuthenticationSession): the person's saved passwords
// and passkeys are there, and the page is never a web view of the app.

import AuthenticationServices
import HearthKit

@MainActor
final class SystemBrowser: NSObject, BrowserPresenter {
    private var session: ASWebAuthenticationSession?
    private var ended: Ended?
    private var startedAt = ContinuousClock.now
    /// How long the sheet may take to come up: a cancel before it is up
    /// ends the session but leaves the sheet, once it appears, open.
    private static let presenting = Duration.seconds(3)

    func present(_ url: URL) {
        let ended = Ended()
        // The grant is decided by polling, not by a redirect back: the
        // callback scheme only gives the session its required form.
        // AuthenticationServices calls the handler on its own queue: it must
        // not be the main actor's (Swift 6 checks, and stops the app).
        let session = ASWebAuthenticationSession(url: url, callback: .customScheme("hearth")) { @Sendable _, _ in
            ended.set()
        }
        // Each platform as its sheet behaves (iOS 26.5, macOS 26 runners):
        // on iOS the shared session (the system asks first, and the
        // person's Safari sign-in carries over) is the one cancel closes; an
        // ephemeral sheet stayed open after the grant was decided. On the
        // Mac the shared session's question stayed on screen after it, so
        // the Mac's is ephemeral (passkeys and saved passwords still fill
        // in on Hearth's page).
        #if os(macOS)
        session.prefersEphemeralWebBrowserSession = true
        #else
        session.prefersEphemeralWebBrowserSession = false
        #endif
        session.presentationContextProvider = self
        session.start()
        self.session = session
        self.ended = ended
        startedAt = .now
    }

    /// Closes the sheet: once it has had time to come up (a grant decided
    /// within seconds, as the stand-in's, would otherwise leave it open),
    /// then until the session reports that it ended.
    func dismiss() {
        guard let session, let ended else { return }
        self.session = nil
        self.ended = nil
        let wait = Self.presenting - (ContinuousClock.now - startedAt)
        Task {
            if wait > .zero { try? await Task.sleep(for: wait) }
            for _ in 0..<5 {
                session.cancel()
                try? await Task.sleep(for: .seconds(1))
                if ended.value { break }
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
