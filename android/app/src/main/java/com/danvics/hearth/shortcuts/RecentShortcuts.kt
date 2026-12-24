package com.danvics.hearth.shortcuts

import android.content.Context
import android.util.Log
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.FileList
import com.danvics.hearth.core.HearthInterface

/**
 * The launcher's shortcut to the most recent file (a long press on
 * Hearth's icon, and the launcher's search): it opens the file in the
 * app ([AppShortcuts.OPEN_FILE]). It is read from the core's store on
 * the device, never from Hearth, and published off the main thread;
 * signing out and a wipe remove it.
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

    /** Counts the clears: a publish that read the files before one gives
     *  the launcher nothing after it. */
    private var clears = 0

    /** A shortcut to a file: its id (by the file's path), the path, and
     *  the name the launcher shows; [rank] 0 is the most recent. */
    data class Item(val id: String, val path: String, val label: String, val rank: Int)

    /** What [publish] changes: the shortcuts to push and the ids to remove. */
    data class Plan(val push: List<Item>, val remove: List<String>)

    /** The shortcut id of the file at [path]. */
    fun idOf(path: String): String = "file:$path"

    /** The shortcuts for [recent] (Hearth's order, newest first): its
     *  first [MAX] files; folders, and something shared that is not in
     *  one's files (no path), have none. */
    fun items(recent: List<FileEntry>): List<Item> =
        recent.asSequence().filter { !it.isDir && it.path.isNotEmpty() }.take(MAX)
            .mapIndexed { i, e -> Item(idOf(e.path), e.path, e.name, i) }.toList()

    /** From the shortcuts [published] (their ids) to [items]: all of
     *  [items] are pushed (a push updates one that is there), the ones
     *  no longer among them removed. */
    fun plan(published: List<String>, items: List<Item>): Plan {
        val keep = items.map { it.id }.toSet()
        return Plan(items, published.filter { it !in keep })
    }

    /**
     * Brings the launcher's shortcuts to the recent files on the device.
     * Blocking (the store and the launcher): call it off the main thread.
     * Signed out, there is nothing to publish; [clear] has removed them.
     * The store is read outside the lock: a wipe clears on the core's
     * thread.
     */
    fun publish(context: Context, core: HearthInterface) {
        val before = synchronized(this) { clears }
        val recent = try {
            core.listPage(FileList.RECENT, null, 0uL, (MAX * 4).toULong()).map { it.entry }
        } catch (e: CoreException) {
            Log.w(TAG, "recent", e)
            return
        }
        give(context, items(recent), before)
    }

    /** Gives the launcher [items], unless they were cleared since [before]. */
    @Synchronized
    private fun give(context: Context, items: List<Item>, before: Int) {
        if (before != clears) return
        val plan = plan(ShortcutManagerCompat.getDynamicShortcuts(context).map { it.id }, items)
        if (plan.remove.isNotEmpty()) ShortcutManagerCompat.removeDynamicShortcuts(context, plan.remove)
        // The least recent first: each push ranks above the ones before it
        // where a launcher orders by use.
        for (item in plan.push.asReversed()) {
            val info = ShortcutInfoCompat.Builder(context, item.id)
                .setShortLabel(item.label)
                .setLongLabel(item.label)
                .setRank(item.rank)
                .setIcon(IconCompat.createWithResource(context, R.drawable.shortcut_file))
                .setIntent(AppShortcuts.openFile(context, item.path))
                .build()
            ShortcutManagerCompat.pushDynamicShortcut(context, info)
        }
    }

    /** Removes every shortcut to a file (signed out, or the device wiped). */
    @Synchronized
    fun clear(context: Context) {
        clears++
        ShortcutManagerCompat.removeAllDynamicShortcuts(context)
    }
}
