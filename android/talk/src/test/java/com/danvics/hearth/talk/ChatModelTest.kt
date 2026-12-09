package com.danvics.hearth.talk

import com.danvics.hearth.talk.chat.ChatItem
import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.Presence
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Day
import com.danvics.hearth.talk.model.Link
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.Status
import com.danvics.hearth.talk.model.TextPart
import com.danvics.hearth.talk.samples.SampleTalk
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** One chat over the sample chats (the mockups' chat with Ada). */
class ChatModelTest {
    @get:Rule val main = MainRule()
    private val ada = 2L

    private fun bubbles(m: ChatModel) = m.ui.value.items.filterIsInstance<ChatItem.Bubble>()

    @Test fun days_and_runs() {
        val m = ChatModel(Samples.talk(), Samples.times, ada)
        val items = m.ui.value.items
        assertEquals(Day.Yesterday, (items[0] as ChatItem.DayLine).day)
        assertEquals(listOf(Day.Yesterday, Day.Today), items.filterIsInstance<ChatItem.DayLine>().map { it.day })
        val b = bubbles(m)
        // "I'll bring the cool box" and "See you at 6 then" are one run.
        val cool = b.first { (it.message.body as? Body.Text)?.text?.startsWith("I’ll bring") == true }
        val six = b.last()
        assertTrue(cool.first && !cool.last)
        assertTrue(!six.first && six.last)
        // The reply quotes the photo, which is loaded.
        val reply = b.first { it.message.replyTo != null }
        assertTrue(reply.quoted?.body is Body.Photo)
        assertEquals(Presence.Online, m.ui.value.presence)
    }

    /** The chat with the sample links: each message's words are runs of
     *  plain text and links by the core's rules; a tracking link is drawn
     *  shortened and opens whole; names with underscores stay words. */
    @Test fun links_are_found_and_long_ones_shortened() {
        val m = ChatModel(Samples.talk(), Samples.times, SampleTalk.LINKS_ROOM)
        val b = bubbles(m).associateBy { it.message.key }
        assertEquals(listOf(TextPart("https://example.com/guide", Link("https://example.com/guide", "https://example.com/guide", "https://example.com/guide"))), b.getValue("link-1").parts)
        assertTrue(SampleTalk.LONG_LINK.length > 300)
        assertEquals(listOf(SampleTalk.LONG_LINK), b.getValue("link-2").links.map { it.address })
        assertEquals(listOf("shop.example.com/track/click…9f8e7d6c5b4a"), b.getValue("link-2").parts.map { it.text })
        assertEquals(
            listOf("The notes are at ", "https://example.com/wiki/Trip_(2026)?tab=plan&day=2", ", have a look."),
            b.getValue("link-3").parts.map { it.text },
        )
        assertEquals(listOf("mailto:ada@example.com", "https://www.example.org/contact"), b.getValue("link-4").links.map { it.address })
        assertEquals(listOf("ada@example.com", "https://www.example.org/contact"), b.getValue("link-4").links.map { it.copy })
        assertTrue(b.getValue("link-5").links.isEmpty())
        assertEquals(listOf("Rename trip_plan_final_v2.txt to trip_plan.txt, not __draft__"), b.getValue("link-5").parts.map { it.text })
        assertEquals(listOf("+234-800-555-0100"), b.getValue("link-7").links.map { it.copy })
        assertEquals(Presence.Members(5), m.ui.value.presence)
    }

    @Test fun sending_shows_at_once_and_clears_the_reply() {
        val m = ChatModel(Samples.talk(), Samples.times, ada)
        val photo = bubbles(m).first { it.message.body is Body.Photo }.message
        m.replyTo(photo)
        m.setDraft("Lovely")
        m.send()
        val last = bubbles(m).last().message
        assertEquals(Body.Text("Lovely"), last.body)
        assertEquals("Lekki at sunset", last.replyTo?.text)
        assertNull(m.ui.value.replyTo)
        assertEquals("", m.ui.value.draft)
    }

    @Test fun blank_is_not_sent() {
        val m = ChatModel(Samples.talk(), Samples.times, ada)
        val before = bubbles(m).size
        m.setDraft("   ")
        m.send()
        assertEquals(before, bubbles(m).size)
    }

    @Test fun reactions_toggle_and_delete() {
        val m = ChatModel(Samples.talk(), Samples.times, ada)
        val first = bubbles(m).first().message
        m.react(first, "👍")
        assertEquals(listOf("👍"), bubbles(m).first().message.reactions.filter { it.mine }.map { it.emoji })
        m.react(bubbles(m).first().message, "👍")
        assertTrue(bubbles(m).first().message.reactions.none { it.mine })
        m.delete(bubbles(m).first().message, forEveryone = true)
        assertEquals(Body.Deleted, bubbles(m).first().message.body)
        val count = bubbles(m).size
        m.delete(bubbles(m).first().message, forEveryone = false)
        assertEquals(count - 1, bubbles(m).size)
    }

    /** The budgets (docs/plans/talk-core.md, 8): a chat's 50 newest folded
     *  well inside a frame; the column for a 10,000-message window too. */
    @Test fun folding_stays_inside_the_budget() {
        val messages = (1..10_000).map { i ->
            Message(
                "k$i", i.toLong(), ada, if (i % 3 == 0) 1 else 2, "x", i % 3 == 0, false,
                Samples.now - (10_000 - i) * 60_000L, Body.Text("message $i"), null, emptyList(), Status.Read, false, true,
            )
        }
        repeat(20) { ChatModel.fold(messages.takeLast(50), Samples.times) } // warm up
        val t50 = System.nanoTime()
        ChatModel.fold(messages.takeLast(50), Samples.times)
        val ms50 = (System.nanoTime() - t50) / 1e6
        assertTrue("50 messages folded in $ms50 ms (budget 16)", ms50 < 16)
        val t10k = System.nanoTime()
        val folded = ChatModel.fold(messages, Samples.times)
        val ms10k = (System.nanoTime() - t10k) / 1e6
        assertTrue("10,000 messages folded in $ms10k ms (budget 100)", ms10k < 100)
        assertEquals(10_000, folded.count { it is ChatItem.Bubble })
    }

    @Test fun editing_changes_ones_own_words() {
        val m = ChatModel(Samples.talk(), Samples.times, ada)
        m.setDraft("Running late")
        m.send()
        val mine = bubbles(m).last().message
        m.edit(mine)
        assertEquals("Running late", m.ui.value.draft)
        m.setDraft("Running ten minutes late")
        m.send()
        val after = bubbles(m).first { it.message.key == mine.key }.message
        assertEquals(Body.Text("Running ten minutes late"), after.body)
        assertTrue(after.edited)
        assertNull(m.ui.value.editing)
        // Someone else's message is never edited.
        val theirs = bubbles(m).first { !it.message.own && it.message.body is Body.Text }.message
        m.edit(theirs)
        assertNull(m.ui.value.editing)
    }

    @Test fun pins_show_in_the_bar_and_go_on_unpin() {
        val m = ChatModel(Samples.talk(), Samples.times, ada)
        val first = bubbles(m).first { it.message.body is Body.Text }.message
        val photo = bubbles(m).first { it.message.body is Body.Photo }.message
        m.pin(first, true)
        m.pin(photo, true)
        assertEquals(2, m.ui.value.pins.size)
        assertTrue(bubbles(m).first { it.message.key == first.key }.message.pinned)
        assertEquals(0, m.ui.value.pinShown)
        m.nextPin()
        assertEquals(1, m.ui.value.pinShown)
        m.nextPin()
        assertEquals(0, m.ui.value.pinShown)
        m.pin(first, false)
        assertEquals(listOf(photo.key), m.ui.value.pins.map { it.message.key })
    }

    @Test fun selecting_copies_and_deletes_the_chosen() {
        val m = ChatModel(Samples.talk(), Samples.times, ada)
        val texts = bubbles(m).map { it.message }.filter { it.body is Body.Text }
        m.startSelect(texts[0])
        m.toggleSelect(texts[1])
        assertEquals(setOf(texts[0].key, texts[1].key), m.ui.value.selected)
        assertEquals(2, m.selectedText().lines().size)
        m.toggleSelect(texts[1])
        m.toggleSelect(texts[0])
        assertNull("the last one unchosen ends selecting", m.ui.value.selected)
        m.startSelect(texts[0])
        val before = bubbles(m).size
        m.deleteSelected(forEveryone = false)
        assertNull(m.ui.value.selected)
        assertEquals(before - 1, bubbles(m).size)
    }

    @Test fun a_thread_opens_over_the_chat_and_counts_its_replies() {
        val talk = Samples.talk()
        val m = ChatModel(talk, Samples.times, ada)
        val root = bubbles(m).first { it.message.body is Body.Text }.message
        m.openThread(root)
        val t = com.danvics.hearth.talk.chat.ThreadModel(talk, Samples.times, ada, root.key)
        t.setDraft("About that")
        t.send()
        val thread = t.ui.value.items.filterIsInstance<ChatItem.Bubble>().map { it.message }
        assertEquals(root.key, thread.first().key)
        assertEquals(Body.Text("About that"), thread.last().body)
        assertEquals(2, thread.size)
        assertEquals(1, bubbles(m).first { it.message.key == root.key }.message.replies)
        assertEquals(root.key, m.ui.value.thread?.key)
        m.openThread(null)
        assertNull(m.ui.value.thread)
    }
}
