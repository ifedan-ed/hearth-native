// Passkeys: the WebAuthn JSON the core speaks, and the values the
// platform's passkey API takes and gives (AuthenticationServices on Apple).

import Foundation

/// A passkey prompt read from the core's `request_json` (WebAuthn's
/// `publicKey` request options), in the form the platform API takes.
public struct PasskeyChallenge: Equatable, Sendable {
    /// The relying party (`rpId`): Hearth's host.
    public let relyingParty: String
    public let challenge: Data
    /// The credentials Hearth allows; empty for a passkey alone, where the
    /// person picks one of theirs.
    public let allowedCredentials: [Data]
    /// `required`, `preferred` or `discouraged`, as Hearth asked.
    public let userVerification: String?
    /// The PRF extension's first salt (`extensions.prf.eval.first`): Talk's
    /// key is unlocked by the passkey's PRF output for it; nil for sign-in.
    public let prfSalt: Data?

    /// Reads the options. Fails when the challenge or the relying party is
    /// missing: Hearth always sends both, and a guess would only fail later
    /// at the platform with a vaguer error.
    public init(json: String) throws {
        struct Options: Decodable {
            struct Credential: Decodable { let id: String }
            struct Extensions: Decodable {
                struct PRF: Decodable {
                    struct Eval: Decodable { let first: String }
                    let eval: Eval?
                }
                let prf: PRF?
            }
            let challenge: String
            let rpId: String?
            let allowCredentials: [Credential]?
            let userVerification: String?
            let extensions: Extensions?
        }
        let o = try JSONDecoder().decode(Options.self, from: Data(json.utf8))
        guard let challenge = Data(base64URL: o.challenge) else { throw PasskeyError.malformed("challenge") }
        guard let rp = o.rpId, !rp.isEmpty else { throw PasskeyError.malformed("rpId") }
        relyingParty = rp
        self.challenge = challenge
        allowedCredentials = try (o.allowCredentials ?? []).map {
            guard let id = Data(base64URL: $0.id) else { throw PasskeyError.malformed("allowCredentials") }
            return id
        }
        userVerification = o.userVerification
        if let first = o.extensions?.prf?.eval?.first {
            guard let salt = Data(base64URL: first) else { throw PasskeyError.malformed("prf") }
            prfSalt = salt
        } else {
            prfSalt = nil
        }
    }
}

/// The platform's answer to a ``PasskeyChallenge``.
public struct PasskeyAssertion: Equatable, Sendable {
    public let credentialID: Data
    public let clientDataJSON: Data
    public let authenticatorData: Data
    public let signature: Data
    public let userHandle: Data?
    /// The PRF's output for the challenge's salt, when one was asked.
    public let prfOutput: Data?

    public init(credentialID: Data, clientDataJSON: Data, authenticatorData: Data, signature: Data, userHandle: Data?,
                prfOutput: Data? = nil) {
        self.credentialID = credentialID
        self.clientDataJSON = clientDataJSON
        self.authenticatorData = authenticatorData
        self.signature = signature
        self.userHandle = userHandle
        self.prfOutput = prfOutput
    }

    /// The WebAuthn credential JSON the core sends to Hearth: binary
    /// members as base64url, as a browser's `PublicKeyCredential.toJSON()`.
    public func json() -> String {
        struct Response: Encodable {
            let clientDataJSON: String
            let authenticatorData: String
            let signature: String
            let userHandle: String?
        }
        struct Credential: Encodable {
            let id: String
            let rawId: String
            let type = "public-key"
            let authenticatorAttachment = "platform"
            let response: Response
            let clientExtensionResults: [String: String] = [:]
        }
        let id = credentialID.base64URL
        let c = Credential(id: id, rawId: id, response: Response(
            clientDataJSON: clientDataJSON.base64URL,
            authenticatorData: authenticatorData.base64URL,
            signature: signature.base64URL,
            userHandle: userHandle?.base64URL))
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        // Encoding plain strings into JSON cannot fail.
        return String(decoding: try! encoder.encode(c), as: UTF8.self)
    }
}

/// The options Hearth sent cannot be read.
public enum PasskeyError: Error, Equatable {
    case malformed(String)
}

/// The platform's passkey prompt, implemented by the app. Throws
/// `CancellationError` when the person dismisses it.
@MainActor
public protocol PasskeyAuthorizer {
    func assertion(for challenge: PasskeyChallenge) async throws -> PasskeyAssertion
}

extension Data {
    /// Base64url without padding (RFC 4648 section 5), as WebAuthn writes it.
    public var base64URL: String {
        base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    /// Reads base64url, padded or not.
    public init?(base64URL: String) {
        var s = base64URL.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        s += String(repeating: "=", count: (4 - s.count % 4) % 4)
        self.init(base64Encoded: s)
    }
}
