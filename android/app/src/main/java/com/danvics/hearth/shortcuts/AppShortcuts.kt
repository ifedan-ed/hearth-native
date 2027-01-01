package com.danvics.hearth.shortcuts

import android.content.Context
import android.content.Intent
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.links.LinkRoute

/**
 * The app's quick actions from outside it: intent actions on the one
 * activity, which the launcher's shortcuts (res/xml/shortcuts.xml: a long
 * press on Hearth's icon, and the launcher's search), the shortcuts to
 * the recent files ([RecentShortcuts]) and other apps' automation use.
 * The manifest's filter, shortcuts.xml and this object name the same
 * actions (ShortcutsFilesTest holds them together). Each is a
 * [LinkRoute] the shell follows, after sign-in when need be.
 */
object AppShortcuts {
    /** A new note. */
    const val NEW_NOTE = "com.danvics.hearth.NEW_NOTE"

    /** A Quick Note, in Quick Notes. */
    const val QUICK_NOTE = "com.danvics.hearth.QUICK_NOTE"

    /** The file picker, uploading where New does: the folder Files shows,
     *  else the top one. */
    const val UPLOAD_FILES = "com.danvics.hearth.UPLOAD_FILES"

    /** The picker of photos and videos, uploading as [UPLOAD_FILES]. */
    const val UPLOAD_PHOTOS = "com.danvics.hearth.UPLOAD_PHOTOS"

    /** The document scanner, into the top folder. */
    const val SCAN = "com.danvics.hearth.SCAN"

    /** Files' search. */
    const val SEARCH = "com.danvics.hearth.SEARCH"

    /** A new task: Tasks' Inbox with quick add ready to type in. */
    const val NEW_TASK = "com.danvics.hearth.NEW_TASK"

    /** A file opened, its path in [EXTRA_PATH]. */
    const val OPEN_FILE = "com.danvics.hearth.OPEN_FILE"

    /** [OPEN_FILE]'s file: its path in the person's tree. */
    const val EXTRA_PATH = "com.danvics.hearth.extra.PATH"

    /** The route [intent] asks for, when it is one of these actions. */
    fun routeOf(intent: Intent): LinkRoute? = routeOf(intent.action, intent.getStringExtra(EXTRA_PATH))

    /** The route of [action] ([path]: [OPEN_FILE]'s file); null for any
     *  other action, and for [OPEN_FILE] without a file. */
    fun routeOf(action: String?, path: String?): LinkRoute? = when (action) {
        NEW_NOTE -> LinkRoute.NewNote(quick = false)
        QUICK_NOTE -> LinkRoute.NewNote(quick = true)
        UPLOAD_FILES -> LinkRoute.Upload(photos = false)
        UPLOAD_PHOTOS -> LinkRoute.Upload(photos = true)
        SCAN -> LinkRoute.Scan
        SEARCH -> LinkRoute.Search
        NEW_TASK -> LinkRoute.NewTask
        OPEN_FILE -> path?.takeIf { it.startsWith("/") && it.length > 1 }?.let(LinkRoute::OpenFile)
        else -> null
    }

    /** The activity's intent that opens the file at [path]. */
    fun openFile(context: Context, path: String): Intent =
        Intent(OPEN_FILE).setClass(context, MainActivity::class.java).putExtra(EXTRA_PATH, path)
}
