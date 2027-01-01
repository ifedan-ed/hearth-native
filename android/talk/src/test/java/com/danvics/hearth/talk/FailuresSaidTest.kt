package com.danvics.hearth.talk

import com.danvics.hearth.core.CoreException
import com.danvics.hearth.talk.chat.ChatItem
import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.DetailsModel
import com.danvics.hearth.talk.chat.LaterModel
import com.danvics.hearth.talk.chat.LaterNote
import com.danvics.hearth.talk.chat.PickerModel
import com.danvics.hearth.talk.list.ChatListModel
import com.danvics.hearth.talk.model.TalkService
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
