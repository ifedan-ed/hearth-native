package com.danvics.hearth.platform

import com.danvics.hearth.core.KeptAccount
import com.danvics.hearth.core.SecretStore
import com.danvics.hearth.core.pushIsAnothers
import org.json.JSONObject

/**
 * Whether a push is for whoever is signed in on this device, by what
 * [secrets] holds alone: a push reaches a closed app, whose core is not
 * made. Not so with nobody signed in (one still on its way when the
 * session ended), nor when the push names another account: of somebody
 * who signed out with Hearth out of reach, whose session goes on there.
 * With a session kept and no account beside it to read, the push is taken.
 */
fun pushIsForHere(secrets: SecretStore, data: Map<String, String>): Boolean =
    secrets.get("session") != null &&
        !pushIsAnothers(JSONObject(data as Map<*, *>).toString(), secrets.get("account")?.let { KeptAccount.Kept(it) } ?: KeptAccount.Unreadable)
