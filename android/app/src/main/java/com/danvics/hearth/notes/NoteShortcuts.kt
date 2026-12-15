package com.danvics.hearth.notes

import android.content.Context
import android.content.Intent
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.danvics.hearth.R
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.shortcuts.AppShortcuts

/**
 * New note and Quick Note pinned to the home screen from Notes' folders.
 * The actions themselves, with the launcher's shortcuts and the routing,
 * are [AppShortcuts]' (one set for the whole app).
 */
object NoteShortcuts {
    /** The activity's intent for a new note ([quick]: a Quick Note). */
    fun intent(context: Context, quick: Boolean): Intent =
        Intent(if (quick) AppShortcuts.QUICK_NOTE else AppShortcuts.NEW_NOTE)
            .setClass(context, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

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
