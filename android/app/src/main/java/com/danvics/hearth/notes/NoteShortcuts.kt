package com.danvics.hearth.notes

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.service.quicksettings.TileService
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.danvics.hearth.R
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.links.LinkRoute

/**
 * New note and Quick Note from outside the app (Apple's Notes and Quick
 * Note shortcuts): the launcher's static shortcuts (res/xml/shortcuts.xml,
 * a long press on Hearth's icon), the same ones pinned to the home screen
 * from Notes' folders, and the Quick Settings tile ([QuickNoteTile]).
 * Each is an intent to the activity with [ACTION]; the shell opens Notes
 * with a new note.
 */
object NoteShortcuts {
    /** The intents' action (also in shortcuts.xml). */
    const val ACTION = "com.danvics.hearth.action.NEW_NOTE"

    /** The extra that makes it a Quick Note (also in shortcuts.xml). */
    const val QUICK = "quick"

    /** The activity's intent for a new note. */
    fun intent(context: Context, quick: Boolean): Intent =
        Intent(ACTION).setClass(context, MainActivity::class.java).putExtra(QUICK, quick).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    /** The route an intent asks for, when it is one of these. */
    fun routeOf(intent: Intent): LinkRoute? =
        if (intent.action == ACTION) LinkRoute.NewNote(intent.getBooleanExtra(QUICK, false)) else null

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

/**
 * The Quick Settings tile: a Quick Note from anywhere, the shade closed
 * behind it.
 */
class QuickNoteTile : TileService() {
    // Before Android 14 the Intent form is the only one there is.
    @android.annotation.SuppressLint("StartActivityAndCollapseDeprecated")
    override fun onClick() {
        super.onClick()
        val intent = NoteShortcuts.intent(this, quick = true)
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(intent)
        }
    }
}
