package com.danvics.hearth.talk

import com.danvics.hearth.core.CoreException
import com.danvics.hearth.talk.chat.ChatItem
import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.DetailsModel
import com.danvics.hearth.talk.chat.LaterModel
import com.danvics.hearth.talk.chat.LaterNote
import com.danvics.hearth.talk.chat.PickerModel
import com.danvics.hearth.talk.chat.ThreadModel
import com.danvics.hearth.talk.list.ChatListModel
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Later
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.TalkService
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

/** What Hearth did not do is said, in Hearth's own words, and nothing is
 *  thrown at the screen. */
class FailuresSaidTest {
    @get:Rule val main = MainRule()
    private val words = "The group is full."

    /** The sample chats, whose changes all fail with [fault]. */
    private fun failing(fault: CoreException): TalkService = object : TalkService by Samples.talk() {
        override suspend fun setPinned(roomId: Long, on: Boolean): Unit = throw fault
        override suspend fun setMuted(roomId: Long, on: Boolean): Unit = throw fault
        override suspend fun leave(roomId: Long): Unit = throw fault
        override suspend fun deleteChat(roomId: Long, forEveryone: Boolean): Unit = throw fault
        override suspend fun setMessagePinned(roomId: Long, key: String, on: Boolean): Unit = throw fault
        override suspend fun draftReply(roomId: Long, key: String): String = throw fault
        override suspend fun schedule(roomId: Long, text: String, atMs: Long, thread: Long) = throw fault
        override suspend fun scheduled(roomId: Long) = throw fault
        override suspend fun stickerPicker() = throw fault
        override fun sendText(roomId: Long, text: String, replyTo: String?): Message = throw fault
        override fun edit(roomId: Long, key: String, text: String): Unit = throw fault
        override fun react(roomId: Long, key: String, emoji: String): Unit = throw fault
        override fun delete(roomId: Long, key: String, forEveryone: Boolean): Unit = throw fault
        override fun retry(roomId: Long, key: String): Unit = throw fault
        override fun sendThreadReply(roomId: Long, rootKey: String, text: String): Message = throw fault
    }

    private val refused get() = failing(CoreException.Refused(409u, "conflict", words))

    /** Pin on a chat with no connection closed Talk: nothing caught it. */
    @Test fun a_chat_not_pinned_does_not_close_the_app() = runTest(main.dispatcher) {
        val m = ChatListModel(failing(CoreException.Offline()), Samples.times)
        val told = ArrayList<String>()
        m.togglePin(m.ui.value.rows.first().room) { told += it }
        assertEquals(listOf(""), told)
    }

    @Test fun the_chat_lists_refusals_are_said() = runTest(main.dispatcher) {
        val m = ChatListModel(refused, Samples.times)
        val room = m.ui.value.rows.first().room
        val told = ArrayList<String>()
        m.toggleMute(room) { told += it }
        m.leave(room) { told += it }
        m.deleteChat(room, forEveryone = false) { told += it }
        assertEquals(listOf(words, words, words), told)
    }

    @Test fun a_message_not_pinned_or_drafted_is_said() {
        val m = ChatModel(refused, Samples.times, 2L)
        val message = m.ui.value.items.filterIsInstance<ChatItem.Bubble>().first().message
        m.pin(message, true)
        assertEquals(words, m.ui.value.problem)
        m.said()
        m.draft(message)
        assertEquals(words, m.ui.value.problem)
    }

    /** A store that cannot be written closed Talk at a press: nothing caught
     *  it. What was written stays in the field. */
    @Test fun what_the_store_did_not_take_does_not_close_the_app() {
        val talk = refused
        val m = ChatModel(talk, Samples.times, 2L)
        val own = m.ui.value.items.filterIsInstance<ChatItem.Bubble>().map { it.message }.first { it.own && it.seq > 0 && it.body is Body.Text }
        val presses = listOf<() -> Unit>(
            { m.react(own, "\uD83D\uDC4D") }, { m.delete(own, forEveryone = true) }, { m.retry(own) },
            { m.startSelect(own); m.deleteSelected(forEveryone = false) },
        )
        for (press in presses) {
            press()
            assertEquals(words, m.ui.value.problem)
            m.said()
        }
        m.replyTo(own)
        m.setDraft("On my way")
        m.send()
        assertEquals(words, m.ui.value.problem)
        assertEquals("On my way", m.ui.value.draft)
        assertEquals(own, m.ui.value.replyTo)
        m.said()
        m.edit(own)
        m.setDraft("Other words")
        m.send()
        assertEquals(words, m.ui.value.problem)
        assertEquals("Other words", m.ui.value.draft)
        assertEquals(own, m.ui.value.editing)
        val thread = ThreadModel(talk, Samples.times, 2L, own.key)
        thread.setDraft("About that")
        thread.send()
        assertEquals(words, thread.ui.value.problem)
        assertEquals("About that", thread.ui.value.draft)
    }

    /** Words Hearth would not send later come back before what was written
     *  meanwhile, and wait while another message is being edited. */
    @Test fun refused_words_overwrite_nothing_newer() = runTest(main.dispatcher) {
        val answer = CompletableDeferred<Unit>()
        val talk = object : TalkService by Samples.talk() {
            override suspend fun schedule(roomId: Long, text: String, atMs: Long, thread: Long): Later {
                answer.await()
                throw CoreException.Offline()
            }
        }
        val writing = ChatModel(talk, Samples.times, 2L)
        writing.setDraft("Happy birthday!")
        writing.schedule(Samples.now + 3_600_000)
        assertEquals("", writing.ui.value.draft)
        writing.setDraft("Are you there?")
        val editing = ChatModel(talk, Samples.times, 2L)
        editing.setDraft("Happy birthday!")
        editing.schedule(Samples.now + 3_600_000)
        editing.edit(editing.ui.value.items.filterIsInstance<ChatItem.Bubble>().map { it.message }.first { it.own && it.seq > 0 && it.body is Body.Text })
        editing.setDraft("Other words")
        answer.complete(Unit)
        assertEquals("Happy birthday!\nAre you there?", writing.ui.value.draft)
        assertEquals("Other words", editing.ui.value.draft)
        editing.cancelEdit()
        assertEquals("Happy birthday!", editing.ui.value.draft)
    }

    @Test fun refusals_are_in_hearths_words() = runTest(main.dispatcher) {
        val chat = ChatModel(refused, Samples.times, 2L)
        chat.setDraft("Happy birthday!")
        chat.schedule(Samples.now + 3_600_000)
        assertEquals(LaterNote.Failed(words), chat.ui.value.laterNote)
        assertEquals(words, LaterModel(refused, 2L).ui.value.error)
        val details = DetailsModel(refused, 2L)
        details.leave {}
        assertEquals(words, details.ui.value.error)
        val picker = PickerModel(refused, 2L, CoroutineScope(main.dispatcher))
        picker.load()
        assertEquals(words, picker.ui.value.error)
    }
}
