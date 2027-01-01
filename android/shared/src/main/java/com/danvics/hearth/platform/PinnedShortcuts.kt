package com.danvics.hearth.platform

import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import java.security.MessageDigest

/**
 * The shortcuts of an account's own things (a file of Hearth's, a chat of
 * Talk's) that the person dragged onto the home screen. Android lets no
 * app remove one, and one that is only disabled keeps its name under a
 * greyed icon. So as the account goes they are first given a plain name
 * and then disabled ([hide]): a tap says why and opens nothing. When the
 * same account is back, its own get their names and work again ([show]).
 *
 * Their ids name neither the thing nor the account ([id]): an id stays
 * with Android as long as the shortcut does, and two accounts' files of
 * the same name are two shortcuts.
 */
object PinnedShortcuts {
    private const val TAG = "hearth.shortcuts"

    /** What a hidden one is: its plain name and picture, what a tap says,
     *  and an intent that opens nothing of the account. */
    class Hidden(val label: String, val icon: Int, val message: String, val intent: Intent)

    /** Whose things they are: the Hearth and the account on it. */
    fun owner(origin: String, userId: Long): String = "$origin\n$userId"

    /** The id of [owner]'s [thing] (a path, a chat's number) of a [kind]
     *  ("file:", "chat:"): always the same, and it cannot be read back. */
    fun id(kind: String, owner: String, thing: String): String {
        val sum = MessageDigest.getInstance("SHA-256").digest("$owner\n$thing".toByteArray())
        return kind + sum.take(16).joinToString("") { "%02x".format(it) }
    }

    /** The ones of [kind] on the home screen, hidden or not. */
    fun of(context: Context, kind: String): List<ShortcutInfoCompat> =
        ShortcutManagerCompat.getShortcuts(context, ShortcutManagerCompat.FLAG_MATCH_PINNED).filter { it.id.startsWith(kind) }

    /**
     * Takes the names off every one of [kind] and disables it. With
     * [keepIntent] each keeps what it opens, which only the app itself can
     * read, so that [show] can bring it back; without, nothing of it
     * stays. Doing it again is harmless, and wanted: Android refuses new
     * names from an app that has asked for many while out of sight. A
     * refusal of Android's never stops the sign-out or wipe that asks.
     */
    fun hide(context: Context, kind: String, hidden: Hidden, keepIntent: Boolean) {
        try {
            val pins = of(context, kind)
            if (pins.isEmpty()) return
            val plain = pins.map {
                ShortcutInfoCompat.Builder(context, it.id)
                    .setShortLabel(hidden.label)
                    .setLongLabel(hidden.label)
                    .setDisabledMessage(hidden.message)
                    .setIcon(IconCompat.createWithResource(context, hidden.icon))
                    .setIntent(if (keepIntent) it.intent else hidden.intent)
                    .build()
            }
            if (!ShortcutManagerCompat.updateShortcuts(context, plain)) Log.w(TAG, "names not taken off yet")
            ShortcutManagerCompat.disableShortcuts(context, pins.map { it.id }, hidden.message)
        } catch (e: RuntimeException) {
            Log.w(TAG, "hide", e)
        }
    }

    /** Whether [pin] is not as [name]d and working already. */
    fun needsShowing(pin: ShortcutInfoCompat, name: String): Boolean = !pin.isEnabled || pin.shortLabel.toString() != name

    /** Brings back [infos], the signed-in account's own among them that
     *  are on the home screen, with their names. */
    fun show(context: Context, infos: List<ShortcutInfoCompat>) {
        if (infos.isEmpty()) return
        ShortcutManagerCompat.enableShortcuts(context, infos)
        ShortcutManagerCompat.updateShortcuts(context, infos)
    }
}
