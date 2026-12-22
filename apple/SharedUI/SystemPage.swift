// The server's own sign-in page in the system's browser sheet
// (ASWebAuthenticationSession), for Hearth and Hearth Talk: never a web view
// of the app, which would see what is typed and has no passkeys.
//
// The system hands the answer (an address of the app's own scheme) to the
// app that opened the sheet, whoever else on the device claims the scheme.

import AuthenticationServices
import HearthKit

@MainActor
final class SystemPage: NSObject, PagePresenter {
    /// Kept while the sheet is up.
    private var session: ASWebAuthenticationSession?

    func answer(from page: URL, scheme: String) async throws -> URL {
        defer { session = nil }
        return try await withCheckedThrowingContinuation { continuation in
            let reply = Reply(continuation)
            // Called on AuthenticationServices' own queue: not the main
            // actor's (Swift 6 checks, and stops the app).
            let session = ASWebAuthenticationSession(url: page, callback: .customScheme(scheme)) { @Sendable url, error in
                if let url {
                    reply.send(.success(url))
                } else if let error, (error as? ASWebAuthenticationSessionError)?.code != .canceledLogin {
                    reply.send(.failure(error))
                } else {
                    reply.send(.failure(CancellationError()))
                }
            }
            session.presentationContextProvider = self
            // A sheet of its own that keeps no cookies: nobody stays signed
            // in in Safari for having signed in to the app, and nobody
            // else's Safari session is taken for theirs. Passkeys and saved
            // passwords are offered in it all the same.
            session.prefersEphemeralWebBrowserSession = true
            self.session = session
            if !session.start() { reply.send(.failure(CancellationError())) }
        }
    }
}

/// The one answer to give: a session that cannot start may report it twice.
private final class Reply: @unchecked Sendable {
    // Guards `continuation`: the handler runs on another queue.
    private let lock = NSLock()
    private var continuation: CheckedContinuation<URL, any Error>?

    init(_ continuation: CheckedContinuation<URL, any Error>) { self.continuation = continuation }

    func send(_ result: Result<URL, any Error>) {
        let waiting = lock.withLock {
            defer { continuation = nil }
            return continuation
        }
        waiting?.resume(with: result)
    }
}

extension SystemPage: ASWebAuthenticationPresentationContextProviding {
    nonisolated func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        MainActor.assumeIsolated { Anchor.window() }
    }
}
