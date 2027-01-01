package com.danvics.hearth.talk.platform

import android.content.Context
import android.content.Intent
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.danvics.hearth.platform.PinnedShortcuts
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.TalkService
import kotlinx.coroutines.flow.MutableStateFlow

/**
 * The launcher's shortcuts (a long press on Talk's icon, and the
 * launcher's search): New chat (res/xml/shortcuts.xml) and the newest
 * chats, each opening its chat as its notification's tap does. They show
 * a chat's name and never its words, as the notifications of new messages
 * do ([ChatNotifications]). The chats are read from the core's store on
 * the device; signing out and a wipe remove them (TalkWipe). One
 * the person dragged onto the home screen stays there without the chat's
 * name until the account is back ([PinnedShortcuts]).
 */
object ChatShortcuts {
    /** New chat's action. */
    const val NEW_CHAT = "com.danvics.hearth.talk.NEW_CHAT"

    /** A chat's action, the chat in [ChatNotifications.EXTRA_ROOM]. */
    const val OPEN_CHAT = "com.danvics.hearth.talk.OPEN_CHAT"

    /** How many chats have one: launchers show four shortcuts in all, and
     *  New chat is the first of them. */
    const val MAX = 3

    /** The ids' beginning. */
    private const val KIND = "chat:"

    /** A shortcut to a chat ([id]: [idOf]); its place in the list is its
     *  rank. */
    data class Item(val id: String, val room: Long, val name: String)

    /** The shortcut id of [owner]'s chat [room]. */
    fun idOf(owner: String, room: Long): String = PinnedShortcuts.id(KIND, owner, room.toString())

    /** New chat was asked for from the launcher, until the shell shows
     *  it (after sign-in when need be). */
    val newChat = MutableStateFlow(false)

    /** What the launcher was last given: a change that leaves the newest
     *  chats as they are gives it nothing. Null: not known (the process
     *  is new). */
    private var given: List<Item>? = null

    /** Counts the clears: a publish that read the chats before one gives
     *  the launcher nothing after it. */
    private var clears = 0

    /** The chats of [owner]'s [rooms] with the newest messages, newest first and
     *  pinned or not; one with no message yet has none. */
    fun newest(rooms: List<Room>, owner: String): List<Item> =
        all(rooms.filter { it.lastAtMs > 0 }.sortedByDescending { it.lastAtMs }, owner).take(MAX)

    /** Every chat of [owner]'s [rooms] that has a name, as a shortcut. */
    fun all(rooms: List<Room>, owner: String): List<Item> = rooms.filter { it.name.isNotBlank() }.map { Item(idOf(owner, it.id), it.id, it.name) }

    /** Reads an intent of the launcher's (a chat's own is read by
     *  [ChatNotifications.fromIntent]). Talk opened again from the recent
     *  apps comes with its old intent, which asks for nothing. */
    fun fromIntent(intent: Intent) {
        if (intent.action == NEW_CHAT && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) newChat.value = true
    }

    /**
     * Brings the launcher's shortcuts to [talk]'s newest chats. Blocking
     * (the store and the launcher): call it off the main thread. The
     * store is read outside the lock: a wipe clears on the core's thread.
     */
    fun publish(context: Context, talk: TalkService, owner: String) {
        val before = synchronized(this) { clears }
        val rooms = talk.rooms()
        give(context, newest(rooms, owner), all(rooms, owner), before)
    }

    /** Gives the launcher [items], and the home screen's shortcuts to the
     *  account's chats ([all]) their names, unless they were cleared since
     *  [before]. */
    @Synchronized
    private fun give(context: Context, items: List<Item>, all: List<Item>, before: Int) {
        if (before != clears) return
        val pins = PinnedShortcuts.of(context, KIND).associateBy { it.id }
        PinnedShortcuts.show(
            context,
            all.filter { chat -> pins[chat.id]?.let { PinnedShortcuts.needsShowing(it, chat.name) } == true }.map { info(context, it, 0) },
        )
        if (items == given) return
        val made = items.mapIndexed { rank, item -> info(context, item, rank) }
        // Refused while the system limits an app behind: tried again at
        // the next change.
        if (ShortcutManagerCompat.setDynamicShortcuts(context, made)) given = items
    }

    /** [item] as the launcher takes it. */
    private fun info(context: Context, item: Item, rank: Int): ShortcutInfoCompat = ShortcutInfoCompat.Builder(context, item.id)
        .setShortLabel(item.name)
        .setLongLabel(item.name)
        .setRank(rank)
        .setIcon(IconCompat.createWithResource(context, R.drawable.shortcut_chat))
        .setIntent(Intent(OPEN_CHAT).setClass(context, TalkActivity::class.java).putExtra(ChatNotifications.EXTRA_ROOM, item.room))
        .build()

    /** Removes every chat's shortcut, and takes the names off those on the
     *  home screen (signed out, or the device wiped). */
    @Synchronized
    fun clear(context: Context) {
        clears++
        given = null
        ShortcutManagerCompat.removeAllDynamicShortcuts(context)
        val hidden = PinnedShortcuts.Hidden(
            context.getString(R.string.shortcut_chat_hidden), R.drawable.shortcut_chat, context.getString(R.string.shortcut_signed_out),
            Intent(Intent.ACTION_MAIN).setClass(context, TalkActivity::class.java),
        )
        // The account's own are found again among its chats.
        PinnedShortcuts.hide(context, KIND, hidden, keepIntent = false)
    }
}
