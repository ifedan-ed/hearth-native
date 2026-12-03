package com.danvics.hearth.notes

import android.content.Context
import android.content.Intent
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.danvics.hearth.R
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.links.LinkRoute

/**
 * New note and Quick Note from outside the app (Apple's New Note and
 * Quick Note shortcuts): two intent actions on the activity,
 * [NEW_NOTE] and [QUICK_NOTE], which the launcher's shortcuts
 * (res/xml/shortcuts.xml, a long press on Hearth's icon), the shortcuts
 * pinned to the home screen from Notes' folders, and the system's search
 * use. The shell opens Notes with a new note.
 */
object NoteShortcuts {
    /** A new note (also in shortcuts.xml and the manifest). */
    const val NEW_NOTE = "com.danvics.hearth.NEW_NOTE"

    /** A Quick Note, in Quick Notes (also in shortcuts.xml and the manifest). */
    const val QUICK_NOTE = "com.danvics.hearth.QUICK_NOTE"

    /** The activity's intent for a new note. */
    fun intent(context: Context, quick: Boolean): Intent =
        Intent(if (quick) QUICK_NOTE else NEW_NOTE).setClass(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    /** The route an intent asks for, when it is one of these. */
    fun routeOf(intent: Intent): LinkRoute? = when (intent.action) {
        NEW_NOTE -> LinkRoute.NewNote(quick = false)
        QUICK_NOTE -> LinkRoute.NewNote(quick = true)
        else -> null
    }

    /** Whether the launcher can take a pinned shortcut. */
    fun canPin(context: Context): Boolean = ShortcutManagerCompat.isRequestPinShortcutSupported(context)

    /** Asks the launcher to pin New note (or Quick Note) to the home screen. */
    fun pin(context: Context, quick: Boolean) {
        val info = ShortcutInfoCompat.Builder(context, if (quick) "pinned-quick-note" else "pinned-new-note")
            .setShortLabel(context.getString(if (quick) R.string.quick_note else R.string.new_note))
            .setIcon(IconCompat.createWithResource(context, if (quick) R.drawable.shortcut_quick_note else R.drawable.shortcut_new_note))
            .setIntent(intent(context, quick))
            .build()
        ShortcutManagerCompat.requestPinShortcut(context, info, null)
    }
}
