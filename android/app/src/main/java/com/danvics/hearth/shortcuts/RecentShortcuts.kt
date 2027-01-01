package com.danvics.hearth.shortcuts

import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.FileList
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.platform.PinnedShortcuts

/**
 * The launcher's shortcut to the most recent file (a long press on
 * Hearth's icon, and the launcher's search): it opens the file in the
 * app ([AppShortcuts.OPEN_FILE]). It is read from the core's store on
 * the device, never from Hearth, and published off the main thread;
 * signing out and a wipe remove it. One the person dragged onto the home
 * screen stays there without the file's name until the account is back
 * ([PinnedShortcuts]).
 */
object RecentShortcuts {
    private const val TAG = "hearth.shortcuts"

    /**
     * How many files have a shortcut. Launchers show four shortcuts in
     * all, the fixed ones first; with more fixed ones than fit, Android's
     * own launcher gives up a fixed one for each of the first two of the
     * app's. One file therefore leaves room for Upload files, Upload
     * photos and Scan (shortcuts.xml's first three); a second would put
     * Scan out.
     */
    const val MAX = 1

    /** How far Recent is looked through for a shortcut on the home screen
     *  whose file is no longer known (after a wipe). */
    private const val LOOKED = 100

    /** The ids' beginning. */
    private const val KIND = "file:"

    /** Counts the clears: a publish that read the files before one gives
     *  the launcher nothing after it. */
    private var clears = 0

    /** A shortcut to a file: its id ([idOf]), the path, and
     *  the name the launcher shows; [rank] 0 is the most recent. */
    data class Item(val id: String, val path: String, val label: String, val rank: Int)

    /** What [publish] changes: the shortcuts to push and the ids to remove. */
    data class Plan(val push: List<Item>, val remove: List<String>)

    /** The shortcut id of [owner]'s file at [path]. */
    fun idOf(owner: String, path: String): String = PinnedShortcuts.id(KIND, owner, path)

    /** [owner]'s shortcuts for [recent] (Hearth's order, newest first): its
     *  first [MAX] files; folders, and something shared that is not in
     *  one's files (no path), have none. */
    fun items(recent: List<FileEntry>, owner: String): List<Item> =
        recent.asSequence().filter { !it.isDir && it.path.isNotEmpty() }.take(MAX)
            .mapIndexed { i, e -> Item(idOf(owner, e.path), e.path, e.name, i) }.toList()

    /** From the shortcuts [published] (their ids) to [items]: all of
     *  [items] are pushed (a push updates one that is there), the ones
     *  no longer among them removed. */
    fun plan(published: List<String>, items: List<Item>): Plan {
        val keep = items.map { it.id }.toSet()
        return Plan(items, published.filter { it !in keep })
    }

    /** The files of [owner]'s among the shortcuts on the home screen
     *  ([pinned]: each one's id and the path it opens, if it still has
     *  one), by id: by that path, or else by a file of [recent] with that
     *  id. Another account's are not among them. */
    fun own(pinned: Map<String, String?>, recent: List<FileEntry>, owner: String): Map<String, String> {
        val known = recent.filter { !it.isDir && it.path.isNotEmpty() }.associate { idOf(owner, it.path) to it.path }
        return pinned.mapNotNull { (id, path) ->
            (path?.takeIf { idOf(owner, it) == id } ?: known[id])?.let { id to it }
        }.toMap()
    }

    /**
     * Brings the launcher's shortcuts to the recent files on the device.
     * Blocking (the store and the launcher): call it off the main thread.
     * Signed out, there is nothing to publish; [clear] has removed them.
     * The store is read outside the lock: a wipe clears on the core's
     * thread.
     */
    fun publish(context: Context, core: HearthInterface, origin: String) {
        val before = synchronized(this) { clears }
        val owner = PinnedShortcuts.owner(origin, core.account()?.userId ?: return)
        val recent = try {
            core.listPage(FileList.RECENT, null, 0uL, LOOKED.toULong()).map { it.entry }
        } catch (e: CoreException) {
            Log.w(TAG, "recent", e)
            return
        }
        give(context, items(recent, owner), recent, owner, before)
    }

    /** Gives the launcher [items], and the home screen's shortcuts to
     *  [owner]'s files their names, unless they were cleared since [before]. */
    @Synchronized
    private fun give(context: Context, items: List<Item>, recent: List<FileEntry>, owner: String, before: Int) {
        if (before != clears) return
        val pins = PinnedShortcuts.of(context, KIND).associateBy { it.id }
        val own = own(pins.mapValues { it.value.intent.getStringExtra(AppShortcuts.EXTRA_PATH) }, recent, owner)
        PinnedShortcuts.show(
            context,
            own.map { (id, path) -> Item(id, path, path.substringAfterLast('/'), 0) }
                .filter { PinnedShortcuts.needsShowing(pins.getValue(it.id), it.label) }.map { info(context, it) },
        )
        val plan = plan(ShortcutManagerCompat.getDynamicShortcuts(context).map { it.id }, items)
        if (plan.remove.isNotEmpty()) ShortcutManagerCompat.removeDynamicShortcuts(context, plan.remove)
        // The least recent first: each push ranks above the ones before it
        // where a launcher orders by use.
        for (item in plan.push.asReversed()) {
            ShortcutManagerCompat.pushDynamicShortcut(context, info(context, item))
        }
    }

    /** [item] as the launcher takes it. */
    private fun info(context: Context, item: Item): ShortcutInfoCompat = ShortcutInfoCompat.Builder(context, item.id)
        .setShortLabel(item.label)
        .setLongLabel(item.label)
        .setRank(item.rank)
        .setIcon(IconCompat.createWithResource(context, R.drawable.shortcut_file))
        .setIntent(AppShortcuts.openFile(context, item.path))
        .build()

    /** Removes the shortcut to the file, and takes the names off those on
     *  the home screen: signed out, or the device [wiped], after which
     *  they do not hold their files' paths either. */
    @Synchronized
    fun clear(context: Context, wiped: Boolean = false) {
        clears++
        ShortcutManagerCompat.removeAllDynamicShortcuts(context)
        val hidden = PinnedShortcuts.Hidden(
            context.getString(R.string.shortcut_file_hidden), R.drawable.shortcut_file, context.getString(R.string.shortcut_signed_out),
            Intent(Intent.ACTION_MAIN).setClass(context, MainActivity::class.java),
        )
        PinnedShortcuts.hide(context, KIND, hidden, keepIntent = !wiped)
    }
}
