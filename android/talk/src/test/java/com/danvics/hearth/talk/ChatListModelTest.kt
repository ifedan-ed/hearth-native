package com.danvics.hearth.talk

import com.danvics.hearth.talk.list.ChatListModel
import com.danvics.hearth.talk.model.When
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The chat list over the sample chats (the mockups' list). */
class ChatListModelTest {
    @get:Rule val main = MainRule()

    @Test fun pinned_stand_above_the_rest() {
        val m = ChatListModel(Samples.talk(), Samples.times)
        val ui = m.ui.value
        assertEquals(listOf("Family", "Ada", "Design"), ui.pinned.map { it.shortName })
        assertEquals(
            listOf("Grace Bello", "Sam Adeyemi", "Ngozi Eze", "Five-a-side", "Chidi Obi", "Weekend trip", "Bisi Lawal", "Tunde Bakare"),
            ui.rows.map { it.room.name },
        )
        assertEquals(listOf("Yesterday", "Yesterday"), ui.rows.subList(2, 4).map { if (it.time == When.Yesterday) "Yesterday" else "" })
    }

    @Test fun search_finds_by_name_and_hides_the_pinned_row() {
        val m = ChatListModel(Samples.talk(), Samples.times)
        m.search("ad")
        assertTrue(m.ui.value.searching)
        assertEquals(listOf("Ada Okafor", "Sam Adeyemi"), m.ui.value.rows.map { it.room.name }.sorted())
        assertTrue(m.ui.value.pinned.isEmpty())
    }

    @Test fun swipes_change_the_row_at_once() = runTest(main.dispatcher) {
        val talk = Samples.talk()
        val m = ChatListModel(talk, Samples.times)
        val grace = m.ui.value.rows.first { it.room.name == "Grace Bello" }.room
        m.markRead(grace)
        assertEquals(0, m.ui.value.rows.first { it.room.id == grace.id }.room.unread)
        m.toggleMute(grace)
        assertTrue(m.ui.value.rows.first { it.room.id == grace.id }.room.muted)
        m.togglePin(grace)
        assertTrue(m.ui.value.pinned.any { it.room.id == grace.id })
        assertFalse(m.ui.value.rows.any { it.room.id == grace.id })
    }
}
