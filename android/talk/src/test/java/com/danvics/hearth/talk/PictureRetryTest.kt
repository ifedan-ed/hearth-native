package com.danvics.hearth.talk

import com.danvics.hearth.core.CoreException
import com.danvics.hearth.talk.chat.ChatItem
import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.PictureRetry
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.samples.SampleTalk
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** A chat's picture that could not be fetched: when it is asked for again,
 *  and what is never asked again. */
@OptIn(ExperimentalCoroutinesApi::class)
class PictureRetryTest {
    @get:Rule val main = MainRule()
    private val streams = MutableStateFlow(0L)
    private fun refused(status: Int) = CoreException.Refused(status.toUShort(), "x", "x")

    @Test fun the_pauses_grow_and_end_for_what_waiting_does_not_mend() {
        fun pauses(e: Throwable) = (0 until 8).map { PictureRetry.pause(e, it) }
        val growing = listOf<Long?>(1_000, 2_000, 4_000, 8_000, 15_000, 30_000)
        for (e in listOf(CoreException.Offline(), refused(500), refused(503), refused(429), refused(408))) {
            assertEquals(growing + listOf<Long?>(30_000, 30_000), pauses(e))
        }
        for (e in listOf(CoreException.Internal("could not be opened"), IllegalStateException())) {
            assertEquals(growing + listOf<Long?>(null, null), pauses(e))
        }
        for (e in listOf(refused(404), refused(403), refused(410), CoreException.SignedOut(), CoreException.Wiped())) {
            assertEquals(List<Long?>(8) { null }, pauses(e))
        }
    }

    @Test fun a_picture_is_asked_for_until_it_is_here() = runTest {
        val asked = ArrayList<Long>()
        val got = PictureRetry.file(streams, {}) {
            asked += currentTime
            if (asked.size < 9) throw CoreException.Offline()
            "/photo.jpg"
        }
        assertEquals("/photo.jpg", got)
        assertEquals(listOf<Long>(0, 1_000, 3_000, 7_000, 15_000, 30_000, 60_000, 90_000, 120_000), asked)
    }

    @Test fun a_refusal_is_not_asked_again() = runTest {
        var asked = 0
        assertNull(PictureRetry.file(streams, {}) { asked++; throw refused(404) })
        assertEquals(1, asked)
        assertEquals(0L, currentTime)
    }

    @Test fun off_the_screen_it_stops_and_behind_another_app_it_waits() = runTest {
        var asked = 0
        val front = CompletableDeferred<Unit>()
        val picture = async { PictureRetry.file(streams, { front.await() }) { asked++; throw CoreException.Offline() } }
        advanceTimeBy(60_000)
        assertEquals("the app is behind another", 1, asked)
        front.complete(Unit)
        runCurrent()
        assertEquals(2, asked)
        picture.cancelAndJoin()
        advanceTimeBy(60_000)
        assertEquals("the picture left the screen", 2, asked)
    }

    /** The chat's own: the connection back ends the pause at once. */
    @Test fun the_connection_back_asks_at_once() = runTest {
        val talk = object : TalkService by Samples.talk() {
            override val events = MutableSharedFlow<TalkEvent>()
            val asked = ArrayList<Long>()
            var online = false
            override suspend fun attachment(roomId: Long, key: String): String {
                asked += currentTime
                if (!online) throw CoreException.Offline()
                return "/photo.jpg"
            }
        }
        val chat = ChatModel(talk, Samples.times, SampleTalk.TRIP_ROOM)
        runCurrent()
        val message = chat.ui.value.items.filterIsInstance<ChatItem.Bubble>().first().message
        val picture = async { chat.picture(message) }
        advanceTimeBy(20_000) // Asked at 0, 1, 3, 7 and 15 s; next at 30.
        assertEquals(5, talk.asked.size)
        talk.online = true
        talk.events.emit(TalkEvent.StreamResumed)
        runCurrent()
        assertTrue(picture.isCompleted)
        assertEquals("/photo.jpg", picture.await())
        assertEquals(20_000L, talk.asked.last())
    }
}
