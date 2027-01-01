package com.danvics.hearth.talk

import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.ChatItem
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.samples.SampleTalk
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class VisibleReceiptTest {
    @get:Rule val main = MainRule()

    private class Offline : TalkService by Samples.talk() {
        override val events = MutableSharedFlow<TalkEvent>()
        val attempts = mutableListOf<Long>()
        var online = false

        override suspend fun readVisible(roomId: Long, seq: Long) {
            assertEquals(SampleTalk.TRIP_ROOM, roomId)
            attempts += seq
            val connected = online
            delay(100)
            check(connected)
        }
    }

    @Test fun a_mounted_chat_fetches_the_page_missed_during_a_stream_gap() = runTest {
        val service = Samples.talk()
        val room = SampleTalk.TRIP_ROOM
        val page = service.messages(room, null, 50)
        val talk = object : TalkService by service {
            override val events = MutableSharedFlow<TalkEvent>(extraBufferCapacity = 8)
            var syncs = 0
            override suspend fun syncRoom(roomId: Long) {
                if (++syncs > 1) events.tryEmit(TalkEvent.RoomChanged(roomId))
            }
            override fun messages(roomId: Long, beforeSeq: Long?, limit: Int): List<Message> =
                if (syncs < 2) page.dropLast(2) else page
        }
        val chat = ChatModel(talk, Samples.times, room)
        val watch = launch { chat.watchStream() }
        runCurrent()
        val bubbles = { chat.ui.value.items.filterIsInstance<ChatItem.Bubble>().map { it.message.key } }
        assertEquals(page.dropLast(2).map { it.key }, bubbles())
        talk.events.emit(TalkEvent.StreamResumed)
        runCurrent()
        assertEquals(page.map { it.key }, bubbles())
        watch.cancelAndJoin()
        talk.events.emit(TalkEvent.StreamResumed)
        runCurrent()
        assertEquals(2, talk.syncs)
    }

    @Test fun delayed_failures_retry_the_same_bubble_then_wait_for_a_refresh() = runTest {
        val talk = Offline()
        val chat = ChatModel(talk, Samples.times, SampleTalk.TRIP_ROOM)
        runCurrent()
        assertTrue("opening alone sends no receipt", talk.attempts.isEmpty())
        val visible = launch { chat.readVisible(10) }
        advanceTimeBy(30_000)
        assertEquals(listOf(10L, 10L, 10L), talk.attempts)
        talk.online = true
        talk.events.emit(TalkEvent.StreamResumed)
        advanceTimeBy(2_000)
        assertTrue(visible.isCompleted)
        talk.events.emit(TalkEvent.StreamResumed)
        advanceTimeBy(30_000)
        assertEquals(listOf(10L, 10L, 10L, 10L), talk.attempts)
    }

    @Test fun a_stream_restart_is_kept_if_the_last_failure_arrives_after_it() = runTest {
        val talk = Offline()
        val chat = ChatModel(talk, Samples.times, SampleTalk.TRIP_ROOM)
        val visible = launch { chat.readVisible(10) }
        advanceTimeBy(3_250) // The last offline call started at 3,200 and finishes at 3,300.
        assertEquals(3, talk.attempts.size)
        talk.online = true
        talk.events.emit(TalkEvent.StreamResumed)
        advanceTimeBy(1_000)
        assertTrue(visible.isCompleted)
        assertEquals(listOf(10L, 10L, 10L, 10L), talk.attempts)
    }

    @Test fun a_covered_chat_cancels_both_a_slow_read_and_a_scheduled_retry() = runTest {
        val talk = Offline()
        val chat = ChatModel(talk, Samples.times, SampleTalk.TRIP_ROOM)
        val first = launch { chat.readVisible(10) }
        advanceTimeBy(50)
        first.cancelAndJoin()
        val next = launch { chat.readVisible(13) }
        advanceTimeBy(500)
        next.cancelAndJoin()
        talk.online = true
        talk.events.emit(TalkEvent.StreamResumed)
        advanceTimeBy(30_000)
        assertEquals(listOf(10L, 13L), talk.attempts)
    }
}
