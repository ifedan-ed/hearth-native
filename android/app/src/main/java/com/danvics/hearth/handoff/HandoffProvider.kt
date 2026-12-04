package com.danvics.hearth.handoff

import android.content.ContentProvider
import android.content.ContentValues
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.signin.Handoff

/**
 * Answers Hearth Talk's one question, "is Hearth signed in here to my
 * server, and as whom?" (the server is the query's one argument), with
 * the account's display name and nothing else (Handoff).
 * Readable only by apps holding the signature permission (the manifest's
 * readPermission). Read-only.
 */
class HandoffProvider : ContentProvider() {
    override fun onCreate() = true

    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, args: Array<out String>?, sort: String?): Cursor {
        val c = MatrixCursor(arrayOf(Handoff.NAME))
        val app = context?.applicationContext as? HearthApplication ?: return c
        // Only for the server the asking app is on.
        val services = app.current()?.takeIf { Handoff.sameServer(args?.firstOrNull(), it.origin) } ?: return c
        // The kept session (the core read from the device), no network.
        val account = services.let { s -> s.hearth.account() ?: runCatching { s.hearth.restoreKept() }.getOrNull() }
        if (account != null) c.addRow(arrayOf(account.displayName))
        return c
    }

    override fun getType(uri: Uri): String? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, args: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<out String>?) = 0
}
