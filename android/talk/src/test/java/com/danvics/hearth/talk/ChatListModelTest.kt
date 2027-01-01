package com.danvics.hearth.talk

import com.danvics.hearth.talk.list.ChatListModel
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.TalkService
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
        m.toggleMute(grace) {}
        assertTrue(m.ui.value.rows.first { it.room.id == grace.id }.room.muted)
        m.togglePin(grace) {}
        assertTrue(m.ui.value.pinned.any { it.room.id == grace.id })
        assertFalse(m.ui.value.rows.any { it.room.id == grace.id })
    }

    @Test fun searching_reuses_the_snapshot_and_events_refresh_it_once() = runTest(main.dispatcher) {
        val sample = Samples.talk()
        var reads = 0
        val talk = object : TalkService by sample {
            override fun rooms(): List<Room> {
                reads++
                return sample.rooms()
            }
        }
        val model = ChatListModel(talk, Samples.times)
        assertEquals(1, reads)
        for (text in listOf("g", "gr", "gra", "Grace")) model.search(text)
        assertEquals("Grace Bello", model.ui.value.rows.single().room.name)
        assertEquals(1, reads)
        sample.setPinned(4L, true)
        assertEquals(2, reads)
        assertTrue(model.ui.value.rows.single().room.pinned)
        model.search("")
        assertTrue(model.ui.value.pinned.any { it.room.id == 4L })
        assertEquals(2, reads)
    }

    @Test fun only_a_real_read_or_a_new_server_list_can_clear_notifications() = runTest(main.dispatcher) {
        val sample = Samples.talk()
        var asked = 0L
        val talk = object : TalkService by sample {
            override fun listRequestedMs() = asked
        }
        // Old notifications for Grace (unread) and Ngozi (read).
        // Sam's was replaced while the first request was in flight.
        val posted = mutableMapOf(4L to 10L, 6L to 10L, 5L to 30L)
        val checks = mutableListOf<Long>()
        val model = ChatListModel(talk, Samples.times) { rooms, before ->
            checks.add(before)
            posted.entries.removeAll { (room, time) -> room in rooms && time < before }
        }
        model.search("Sam")
        model.reload()
        assertTrue("cached list cancelled a push", checks.isEmpty())
        asked = 20L
        model.reload()
        assertEquals(listOf(20L), checks)
        assertEquals(setOf(4L, 5L), posted.keys)
        // Same answer, now with an unrelated pin and another search.
        sample.setPinned(7L, true)
        model.search("Grace")
        assertEquals(listOf(20L), checks)
        // A confirmed read while filtered out still clears that chat.
        model.search("Sam")
        sample.markRead(4L)
        assertEquals(setOf(5L), posted.keys)
        // A later successful list can clear an old notification even
        // if the list's visible contents did not change.
        asked = 40L
        model.reload()
        assertEquals(40L, checks.last())
        assertTrue(posted.isEmpty())
    }
}
