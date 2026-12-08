package com.danvics.hearth.talk

import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.LaterModel
import com.danvics.hearth.talk.chat.LaterNote
import com.danvics.hearth.talk.chat.Preset
import com.danvics.hearth.talk.chat.presets
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.chat.ChatItem
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import java.time.ZoneId
import java.time.ZonedDateTime

/** Send later: the menu's times, and a message kept, changed and sent. */
class LaterTest {
    @get:Rule val main = MainRule()
    private val lagos = ZoneId.of("Africa/Lagos")
    private fun ms(y: Int, mo: Int, d: Int, h: Int, mi: Int = 0) = ZonedDateTime.of(y, mo, d, h, mi, 0, 0, lagos).toInstant().toEpochMilli()

    @Test fun the_menus_times() {
        // Tuesday 2026-12-08 10:00: today 18:00, tomorrow 9:00, Monday 9:00.
        assertEquals(
            listOf(Preset.Today(ms(2026, 12, 8, 18)), Preset.Tomorrow(ms(2026, 12, 9, 9)), Preset.Monday(ms(2026, 12, 14, 9))),
            presets(ms(2026, 12, 8, 10), lagos),
        )
        // After 17:00 no "later today".
        assertTrue(presets(ms(2026, 12, 8, 17, 30), lagos).none { it is Preset.Today })
        // On a Sunday tomorrow is Monday: offered once.
        assertEquals(listOf(Preset.Tomorrow(ms(2026, 12, 14, 9))), presets(ms(2026, 12, 13, 20), lagos))
    }

    @Test fun kept_changed_and_sent() {
        val talk = Samples.talk()
        val chat = ChatModel(talk, Samples.times, 2L)
        chat.setDraft("Happy birthday!")
        chat.schedule(System.currentTimeMillis() + 3_600_000)
        assertEquals("", chat.ui.value.draft)
        assertTrue(chat.ui.value.laterNote is LaterNote.Scheduled)
        assertEquals(1, talk.room(2L)?.scheduled)

        val list = LaterModel(talk, 2L)
        val l = list.ui.value.items!!.single()
        assertEquals("Happy birthday!", l.text)
        list.edit(l.id, "Happy birthday, Ada!", null)
        assertEquals("Happy birthday, Ada!", list.ui.value.items!!.single().text)
        list.sendNow(l.id)
        assertTrue(list.ui.value.items!!.isEmpty())
        val last = chat.ui.value.items.filterIsInstance<ChatItem.Bubble>().last().message
        assertEquals(Body.Text("Happy birthday, Ada!"), last.body)
    }
}
