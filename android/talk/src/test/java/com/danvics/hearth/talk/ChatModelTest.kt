package com.danvics.hearth.talk

import com.danvics.hearth.talk.chat.ChatItem
import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.PickedFile
import com.danvics.hearth.talk.chat.Presence
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Day
import com.danvics.hearth.talk.model.Link
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.Status
import com.danvics.hearth.talk.model.MdAlign
import com.danvics.hearth.talk.model.MdBlock
import com.danvics.hearth.talk.model.MdKind
import com.danvics.hearth.talk.model.MdSpan
import com.danvics.hearth.talk.model.plainText
import java.time.DayOfWeek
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
     *  shortened and opens whole; names with underscores stay words, and
     *  what is typed between two pairs of underscores is bold. */
    @Test fun links_are_found_and_long_ones_shortened() {
        val m = ChatModel(Samples.talk(), Samples.times, SampleTalk.LINKS_ROOM)
        val b = bubbles(m).associateBy { it.message.key }
        fun words(key: String) = b.getValue(key).blocks.flatMap { it.spans }.map { it.text }
        val guide = Link("https://example.com/guide", "https://example.com/guide", "https://example.com/guide")
        assertEquals(listOf(MdBlock(spans = listOf(MdSpan("https://example.com/guide", link = guide)))), b.getValue("link-1").blocks)
        assertTrue(SampleTalk.LONG_LINK.length > 300)
        assertEquals(listOf(SampleTalk.LONG_LINK), b.getValue("link-2").links.map { it.address })
        assertEquals(listOf("shop.example.com/track/click…9f8e7d6c5b4a"), words("link-2"))
        assertEquals(listOf("The notes are at ", "https://example.com/wiki/Trip_(2026)?tab=plan&day=2", ", have a look."), words("link-3"))
        assertEquals(listOf("mailto:ada@example.com", "https://www.example.org/contact"), b.getValue("link-4").links.map { it.address })
        assertEquals(listOf("ada@example.com", "https://www.example.org/contact"), b.getValue("link-4").links.map { it.copy })
        assertTrue(b.getValue("link-5").links.isEmpty())
        assertEquals(listOf("Rename trip_plan_final_v2.txt to trip_plan.txt, not ", "draft"), words("link-5"))
        assertEquals(listOf(false, true), b.getValue("link-5").blocks[0].spans.map { it.bold })
        assertEquals(listOf("+234-800-555-0100"), b.getValue("link-7").links.map { it.copy })
        assertEquals(Presence.Members(5), m.ui.value.presence)
    }

    /** The rules of a run (docs/design.md, Hearth Talk, "Bubbles"), in the
     *  samples' group that holds one of everything: a member's name once
     *  at the head of their run, their picture and the tail once at its
     *  foot; one's own bubbles have the tail alone; a direct chat has
     *  neither names nor pictures; a pill for each day. */
    @Test fun a_run_has_one_name_one_picture_and_one_tail() {
        val m = ChatModel(Samples.talk(), Samples.times, SampleTalk.TRIP_ROOM)
        val b = bubbles(m).associateBy { it.message.key }
        fun marks(n: Int) = b.getValue("trip-$n").let { (if (it.showsName) "name " else "") + (if (it.showsAvatar) "picture " else "") + (if (it.last) "tail" else "") }
        // Grace's two (one run), Sam's reply, one's own card and words
        // (one run), Tunde's call.
        assertEquals(listOf("name ", "picture tail", "name picture tail", "", "tail", "name picture tail"), (1..6).map(::marks))
        assertEquals(listOf(Day.Weekday(DayOfWeek.MONDAY), Day.Weekday(DayOfWeek.TUESDAY)), m.ui.value.items.filterIsInstance<ChatItem.DayLine>().map { it.day })
        // The day's first message starts a run whoever wrote the last one.
        assertEquals("name picture tail", marks(7))

        val direct = bubbles(ChatModel(Samples.talk(), Samples.times, ada))
        assertTrue(direct.none { it.showsName || it.showsAvatar })
        assertEquals(listOf(true, true, true, true, false, true, false, false, true, false, true), direct.map { it.last })
    }

    /** Messages further apart than five minutes are two runs, each with
     *  its own tail, though one person wrote both. */
    @Test fun a_pause_ends_a_run() {
        val said = { key: String, minutes: Int ->
            Message(key, 1, 1, 3, "Grace Bello", false, false, Samples.now + minutes * 60_000L, Body.Text("x"), null, emptyList(), Status.Read, false, false)
        }
        val items = ChatModel.fold(listOf(said("p1", 0), said("p2", 4), said("p3", 10)), Samples.times, group = true).filterIsInstance<ChatItem.Bubble>()
        assertEquals(listOf("p1 name", "p2 tail", "p3 name tail"), items.map { it.message.key + (if (it.showsName) " name" else "") + (if (it.last) " tail" else "") })
    }

    /** A call's line stands alone: never in a run with the bubbles or the
     *  calls around it, so the gap between runs stands above it and above
     *  the line after it. */
    @Test fun a_call_line_stands_alone() {
        val mine = { key: String, minutes: Int, body: Body ->
            Message(key, 1, 1, 1, "Me", true, false, Samples.now + minutes * 60_000L, body, null, emptyList(), Status.Read, false, false)
        }
        val items = ChatModel.fold(
            listOf(mine("c1", 0, Body.Call(false)), mine("v1", 1, Body.Text("a")), mine("v2", 1, Body.Text("b")),
                mine("c2", 2, Body.Call(false)), mine("c3", 3, Body.Call(true)), mine("t1", 4, Body.Text("c"))),
            Samples.times, group = false,
        ).filterIsInstance<ChatItem.Bubble>()
        assertEquals(
            listOf("c1 first last", "v1 first", "v2 last", "c2 first last", "c3 first last", "t1 first last"),
            items.map { it.message.key + (if (it.first) " first" else "") + (if (it.last) " last" else "") },
        )
    }

    /** A message's Markdown is the core's blocks (one reader for both
     *  apps), and where a message shows as one line it has no marks. */
    @Test fun markdown_is_blocks_and_one_line_has_no_marks() {
        val m = ChatModel(Samples.talk(), Samples.times, SampleTalk.TRIP_ROOM)
        val b = bubbles(m).associateBy { it.message.key }
        assertEquals(
            listOf(MdKind.Heading(2), MdKind.Item(1, null), MdKind.Item(2, null), MdKind.Item(3, null), MdKind.Item(null, true), MdKind.Item(null, false)),
            b.getValue("trip-7").blocks.map { it.kind },
        )
        assertEquals(listOf<MdKind>(MdKind.Table), b.getValue("trip-9").blocks.map { it.kind })
        assertEquals(listOf(MdKind.Paragraph, MdKind.Code, MdKind.Paragraph), b.getValue("trip-10").blocks.map { it.kind })
        assertEquals("=SUM(B2:B8) / COUNT(B2:B8)", b.getValue("trip-10").blocks[1].text)
        assertEquals(listOf(1, 0), b.getValue("trip-8").blocks.map { it.quote })
        assertEquals(listOf("https://example.org/roads/a1_(north)"), b.getValue("trip-8").links.map { it.address })
        val table = b.getValue("trip-9").blocks[0]
        assertEquals(3, table.rows.size)
        assertEquals(listOf(MdAlign.Left, MdAlign.Left, MdAlign.Right), table.aligns)
        assertEquals(listOf("trip-7"), m.ui.value.pins.map { it.message.key })
        assertEquals("Plan Leave at 7:30 Breakfast in Ibadan Abeokuta There by noon Fuel Snacks", plainText(SampleTalk.TRIP_PLAN))
        assertEquals("bold and code in a link", plainText("**bold** and `code` in [a link](https://example.org)"))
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
        // Neither way of deleting leaves a line behind.
        for (everyone in listOf(true, false)) {
            val gone = bubbles(m).first().message
            val count = bubbles(m).size
            m.delete(gone, forEveryone = everyone)
            assertEquals(count - 1, bubbles(m).size)
            assertTrue(bubbles(m).none { it.message.key == gone.key || it.message.body == Body.Deleted })
        }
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
        repeat(20) { ChatModel.fold(messages.takeLast(50), Samples.times, group = false) } // warm up
        val t50 = System.nanoTime()
        ChatModel.fold(messages.takeLast(50), Samples.times, group = false)
        val ms50 = (System.nanoTime() - t50) / 1e6
        assertTrue("50 messages folded in $ms50 ms (budget 16)", ms50 < 16)
        val t10k = System.nanoTime()
        val folded = ChatModel.fold(messages, Samples.times, group = false)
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

    /** A file the chat does not take is said; the others go, and nothing
     *  is thrown at the screen. The same for a message not forwarded. */
    @Test fun what_cannot_be_sent_is_said() {
        val talk = Samples.talk()
        val refusing = object : com.danvics.hearth.talk.model.TalkService by talk {
            override fun sendFile(roomId: Long, path: String, mime: String, name: String, width: Int, height: Int, caption: String, replyTo: String?): Message {
                if (name == "film.mp4") throw com.danvics.hearth.core.CoreException.Internal("larger than a chat takes (25 MB)")
                return talk.sendFile(roomId, path, mime, name, width, height, caption, replyTo)
            }
            override suspend fun forward(roomId: Long, key: String, to: List<Long>): Unit = throw com.danvics.hearth.core.CoreException.Internal("no room")
        }
        val m = ChatModel(refusing, Samples.times, ada, copying = main.dispatcher)
        val before = bubbles(m).size
        m.sendFiles { listOf(PickedFile("/none", "video/mp4", "film.mp4", 0, 0), PickedFile("/none", "text/plain", "list.txt", 0, 0)) }
        assertEquals("larger than a chat takes (25 MB)", m.ui.value.problem)
        assertEquals(before + 1, bubbles(m).size)
        m.said()
        assertEquals(null, m.ui.value.problem)
        m.forward(bubbles(m).first().message, listOf(1))
        assertEquals("no room", m.ui.value.problem)
    }

    /** Every change the person makes tells the others they are typing, a
     *  correction or a shorter word swiped over a longer one too; an
     *  emptied field and a message put there to be changed do not. The
     *  thread's field as the chat's. */
    @Test fun only_the_persons_own_changes_are_typing() {
        val told = ArrayList<Long>()
        val talk = Samples.talk()
        val counting = object : com.danvics.hearth.talk.model.TalkService by talk {
            override fun typing(roomId: Long) { told += roomId }
        }
        val m = ChatModel(counting, Samples.times, ada)
        m.setDraft("tomorrow")
        m.setDraft("today")
        m.setDraft("today")
        assertEquals(listOf(ada, ada), told)
        m.setDraft("")
        m.edit(bubbles(m).first { it.message.own && it.message.body is Body.Text }.message)
        m.cancelEdit()
        assertEquals(listOf(ada, ada), told)
        val thread = com.danvics.hearth.talk.chat.ThreadModel(counting, Samples.times, ada, bubbles(m).first().message.key)
        thread.setDraft("Yes")
        assertEquals(listOf(ada, ada, ada), told)
    }

    /** Words shared from another app go into the field after what was
     *  written there, and nothing is sent; what was open over the chat
     *  closes, and the words of an edit under way are not mixed in. */
    @Test fun shared_words_wait_in_the_field() {
        val m = ChatModel(Samples.talk(), Samples.times, ada)
        val before = bubbles(m).size
        val own = bubbles(m).first { it.message.own && it.message.body is Body.Text }.message
        m.shared("https://example.com/guide")
        assertEquals("https://example.com/guide", m.ui.value.draft)
        m.setDraft("Look: ")
        m.openThread(own)
        m.showDetails(true)
        m.shared("https://example.com/guide")
        assertEquals("Look:\nhttps://example.com/guide", m.ui.value.draft)
        assertNull(m.ui.value.thread)
        assertEquals(false, m.ui.value.details)
        m.shared("")
        assertEquals("Look:\nhttps://example.com/guide", m.ui.value.draft)
        m.edit(own)
        m.shared("Bread recipe")
        assertNull(m.ui.value.editing)
        assertEquals("Bread recipe", m.ui.value.draft)
        assertEquals(before, bubbles(m).size)
    }
}
