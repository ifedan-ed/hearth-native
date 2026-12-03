// Unlocking Talk's key with a passkey (KeyState.needsPasskey): the core's
// WebAuthn request with the PRF input, the platform's prompt (the shared
// PlatformPasskeys), and the PRF's output handed back to the core.

import HearthKit
import TalkKit

@MainActor
enum TalkPasskeys {
    static func unlock(_ app: TalkAppModel) async {
        guard let talk = app.talk else { return }
        do {
            let challenge = try PasskeyChallenge(json: try talk.passkeyRequest())
            let answer = try await PlatformPasskeys().assertion(for: challenge)
            guard let prf = answer.prfOutput else { return }
            await app.unlock(credentialId: answer.credentialID.base64URL, prfOutput: Array(prf))
        } catch is CancellationError {
            // Dismissed: the button stays.
        } catch {
            app.failed(error)
        }
    }
}
