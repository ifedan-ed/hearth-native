// The platform's passkey prompt (AuthenticationServices) for sign-in and
// for unlocking Hearth Talk's key (the PRF extension): the
// core hands WebAuthn's request options, this turns them into an assertion
// request and the answer back into WebAuthn's values.

import AuthenticationServices
import CryptoKit
import HearthKit
#if os(iOS)
import UIKit
#else
import AppKit
#endif

@MainActor
final class PlatformPasskeys: NSObject, PasskeyAuthorizer {
    private var pending: CheckedContinuation<PasskeyAssertion, any Error>?
    /// Kept while the prompt is up (the controller holds its delegate weakly).
    private var controller: ASAuthorizationController?

    func assertion(for challenge: PasskeyChallenge) async throws -> PasskeyAssertion {
        let provider = ASAuthorizationPlatformPublicKeyCredentialProvider(relyingPartyIdentifier: challenge.relyingParty)
        let request = provider.createCredentialAssertionRequest(challenge: challenge.challenge)
        request.allowedCredentials = challenge.allowedCredentials.map {
            ASAuthorizationPlatformPublicKeyCredentialDescriptor(credentialID: $0)
        }
        if let salt = challenge.prfSalt {
            request.prf = .inputValues(.init(saltInput1: salt))
        }
        if let uv = challenge.userVerification {
            request.userVerificationPreference = ASAuthorizationPublicKeyCredentialUserVerificationPreference(rawValue: uv)
        }
        let controller = ASAuthorizationController(authorizationRequests: [request])
        controller.delegate = self
        controller.presentationContextProvider = self
        self.controller = controller
        return try await withCheckedThrowingContinuation { continuation in
            pending = continuation
            controller.performRequests()
        }
    }

    private func finish(_ result: Result<PasskeyAssertion, any Error>) {
        pending?.resume(with: result)
        pending = nil
        controller = nil
    }
}

extension PlatformPasskeys: ASAuthorizationControllerDelegate {
    nonisolated func authorizationController(controller: ASAuthorizationController,
                                             didCompleteWithAuthorization authorization: ASAuthorization) {
        // AuthenticationServices calls its delegate on the main thread.
        MainActor.assumeIsolated {
            guard let c = authorization.credential as? ASAuthorizationPlatformPublicKeyCredentialAssertion else {
                finish(.failure(PasskeyError.malformed("credential")))
                return
            }
            let prf = c.prf?.first.withUnsafeBytes { Data($0) }
            finish(.success(PasskeyAssertion(credentialID: c.credentialID, clientDataJSON: c.rawClientDataJSON,
                                              authenticatorData: c.rawAuthenticatorData, signature: c.signature,
                                              userHandle: c.userID, prfOutput: prf)))
        }
    }

    nonisolated func authorizationController(controller: ASAuthorizationController, didCompleteWithError error: any Error) {
        let canceled = (error as? ASAuthorizationError)?.code == .canceled
        MainActor.assumeIsolated {
            finish(.failure(canceled ? CancellationError() : error))
        }
    }
}

extension PlatformPasskeys: ASAuthorizationControllerPresentationContextProviding {
    nonisolated func presentationAnchor(for controller: ASAuthorizationController) -> ASPresentationAnchor {
        MainActor.assumeIsolated { Anchor.window() }
    }
}

/// The window a system sheet is shown over.
@MainActor
enum Anchor {
    static func window() -> ASPresentationAnchor {
        #if os(iOS)
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.flatMap(\.windows).first(where: \.isKeyWindow) ?? ASPresentationAnchor()
        #else
        return NSApplication.shared.keyWindow ?? ASPresentationAnchor()
        #endif
    }
}
