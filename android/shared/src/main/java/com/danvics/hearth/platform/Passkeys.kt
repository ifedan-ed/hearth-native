package com.danvics.hearth.platform

import android.app.Activity
import androidx.credentials.CredentialManager
import androidx.credentials.GetCredentialRequest
import androidx.credentials.GetPublicKeyCredentialOption
import androidx.credentials.PublicKeyCredential
import androidx.credentials.exceptions.GetCredentialCancellationException
import androidx.credentials.exceptions.GetCredentialException

/** Asks the platform for a passkey. */
fun interface PasskeyPrompt {
    /**
     * The WebAuthn answer (JSON) to [requestJson] (WebAuthn's request
     * options, as the core hands them), or null when the person cancelled.
     * Throws [PasskeyUnavailable] when no passkey can be used.
     */
    suspend fun get(requestJson: String): String?
}

/** No passkey could be used: none on the device, no provider of them (no
 *  Google Play services), or a server Google cannot check. */
class PasskeyUnavailable(cause: Throwable) : Exception(cause.message, cause)

/**
 * Credential Manager's passkeys: the request JSON goes to the system's
 * sheet whole and the credential's JSON comes back whole; the core reads
 * and checks both.
 */
class CredentialManagerPasskeys(private val activity: Activity) : PasskeyPrompt {
    override suspend fun get(requestJson: String): String? {
        val request = GetCredentialRequest(listOf(GetPublicKeyCredentialOption(requestJson)))
        return try {
            val result = CredentialManager.create(activity).getCredential(activity, request)
            val cred = result.credential as? PublicKeyCredential
                ?: throw PasskeyUnavailable(IllegalStateException("not a passkey: ${result.credential.type}"))
            cred.authenticationResponseJson
        } catch (e: GetCredentialCancellationException) {
            null
        } catch (e: GetCredentialException) {
            throw PasskeyUnavailable(e)
        }
    }
}
