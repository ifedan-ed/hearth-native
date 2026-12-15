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
 * The launcher's shortcuts to the few most recent files (a long press on
 * Hearth's icon, and the launcher's search): each opens its file in the
 * app ([AppShortcuts.OPEN_FILE]). They are read from the core's store on
 * the device, never from Hearth, and published off the main thread;
 * signing out and a wipe remove them all.
 */
object RecentShortcuts {
    private const val TAG = "hearth.shortcuts"

    /** How many files have a shortcut: launchers show four or five
     *  shortcuts in all, the fixed ones first. */
    const val MAX = 4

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
     */
    fun publish(context: Context, core: HearthInterface) {
        val recent = try {
            core.listPage(FileList.RECENT, null, 0uL, (MAX * 4).toULong()).map { it.entry }
        } catch (e: CoreException) {
            Log.w(TAG, "recent", e)
            return
        }
        val plan = plan(ShortcutManagerCompat.getDynamicShortcuts(context).map { it.id }, items(recent))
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
    fun clear(context: Context) {
        ShortcutManagerCompat.removeAllDynamicShortcuts(context)
    }
}
