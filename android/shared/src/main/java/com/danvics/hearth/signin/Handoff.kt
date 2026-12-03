package com.danvics.hearth.signin

import android.content.Context
import android.content.Intent
import android.net.Uri

/**
 * The sign-in handoff between Hearth and Hearth Talk (Android): with Hearth
 * installed and signed in, Talk's sign-in offers "Continue as <name>"; a
 * tap asks Hearth, which shows its confirm sheet (the app's name, Allow,
 * Cancel); on Allow, Hearth's session asks Hearth (the server) for a
 * one-time code for a new session of the asking app's own
 * (app_handoff), and Talk exchanges it for that session (sign_in_handoff),
 * kept in its own sealed store. No token crosses between the apps: only
 * the short-lived, single-use code, inside an explicit intent's result.
 *
 * Both doors (Hearth's provider and activity) are guarded by
 * [PERMISSION], a signature permission declared by the shared manifest:
 * only an app signed with Hearth's key can ask.
 */
object Handoff {
    /** The signature permission both apps hold. */
    const val PERMISSION = "com.danvics.hearth.permission.HANDOFF"

    /** Hearth's package (the app that hands off). */
    const val HEARTH = "com.danvics.hearth"

    /** Hearth's provider answering only the signed-in person's name. */
    const val AUTHORITY = "com.danvics.hearth.handoff"

    /** The provider's one table: the signed-in account's name. */
    val ACCOUNT: Uri = Uri.parse("content://$AUTHORITY/account")

    /** The provider's column. */
    const val NAME = "name"

    /** The action of Hearth's confirm sheet. */
    const val ACTION = "com.danvics.hearth.action.HANDOFF"

    /** The result's extra: the one-time code. */
    const val EXTRA_CODE = "code"

    /** The asking app's client name, as Hearth records the new session's. */
    const val EXTRA_CLIENT = "client"

    /**
     * The name Hearth is signed in as on this device, or null: Hearth not
     * installed, not signed in, or not of our signature (the query is then
     * refused). Blocking: called off the main thread.
     */
    fun signedInName(context: Context): String? = try {
        context.contentResolver.query(ACCOUNT, arrayOf(NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0)?.takeIf { it.isNotBlank() } else null
        }
    } catch (e: SecurityException) {
        null
    } catch (e: IllegalArgumentException) {
        // No such provider: Hearth is not installed.
        null
    }

    /** The explicit intent that opens Hearth's confirm sheet for [client]. */
    fun ask(client: String): Intent = Intent(ACTION).setPackage(HEARTH).putExtra(EXTRA_CLIENT, client)
}
