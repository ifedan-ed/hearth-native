package com.danvics.hearth.talk

import com.danvics.hearth.platform.PinnedShortcuts
import com.danvics.hearth.talk.platform.ChatShortcuts
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The launcher's shortcuts to chats: which chats have one, and the
 *  places that name their actions agreeing. */
class ChatShortcutsTest {
    private val ada = PinnedShortcuts.owner("https://hearth.test", 1)

    @Test fun another_accounts_chat_of_the_same_number_is_another_shortcut() {
        val ben = PinnedShortcuts.owner("https://hearth.test", 2)
        val rooms = Samples.talk().rooms()
        val adas = ChatShortcuts.all(rooms, ada).map { it.id }.toSet()
        assertEquals(rooms.size, adas.size)
        assertTrue(ChatShortcuts.all(rooms, ben).none { it.id in adas })
    }

    @Test fun the_three_newest_chats_pinned_or_not() {
        val rooms = Samples.talk().rooms().take(5).mapIndexed { i, r -> r.copy(lastAtMs = listOf(10L, 50L, 0L, 30L, 40L)[i], pinned = i == 0) }
        val items = ChatShortcuts.newest(rooms, ada)
        assertEquals(listOf(rooms[1], rooms[4], rooms[3]).map { it.id }, items.map { it.room })
        assertEquals(rooms[1].name, items[0].name)
        assertEquals(ChatShortcuts.idOf(ada, rooms[1].id), items[0].id)
    }

    @Test fun a_chat_without_a_message_has_none() {
        val rooms = Samples.talk().rooms().map { it.copy(lastAtMs = 0) }
        assertTrue(ChatShortcuts.newest(rooms, ada).isEmpty())
        assertTrue(ChatShortcuts.newest(emptyList(), ada).isEmpty())
    }

    /** The module's folder (Gradle runs the tests there). */
    private fun source(path: String): String = File("src/main", path).readText()

    @Test fun the_launcher_and_the_manifest_name_the_same_actions() {
        val xml = source("res/xml/shortcuts.xml")
        assertTrue(xml.contains("android:action=\"${ChatShortcuts.NEW_CHAT}\""))
        assertTrue(xml.contains("android:targetClass=\"com.danvics.hearth.talk.app.TalkActivity\""))
        val manifest = source("AndroidManifest.xml")
        for (action in listOf(ChatShortcuts.NEW_CHAT, ChatShortcuts.OPEN_CHAT)) {
            assertTrue(action, manifest.contains("<action android:name=\"$action\" />"))
        }
        assertTrue(manifest.contains("android:name=\"android.app.shortcuts\" android:resource=\"@xml/shortcuts\""))
    }
}
