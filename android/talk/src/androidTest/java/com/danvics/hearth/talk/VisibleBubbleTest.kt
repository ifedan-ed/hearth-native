package com.danvics.hearth.talk

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performScrollToIndex
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.ChatScreen
import com.danvics.hearth.talk.list.Pictures
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.Status
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.Times
import com.danvics.hearth.talk.samples.SampleTalk
import com.danvics.hearth.talk.ui.TalkTheme
import java.time.ZoneOffset
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.flow.MutableSharedFlow
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Mount the real reversed column and its floating bars. A pending
 *  send at the foot must not hide a numbered bubble from receipts. */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class VisibleBubbleTest {
    @get:Rule val compose = createComposeRule()

    private val room = SampleTalk.LONG_ROOM
    private val sample = SampleTalk({ null }, ZoneOffset.UTC, long = 40)
    private val incoming = sample.messages(room, null, 40).first { !it.own }
    private val rows = (1L..40L).map { seq ->
        incoming.copy(key = "line-$seq", seq = seq, body = Body.Text("Line $seq"), replyTo = null)
    }.toMutableList()
    private val pending = incoming.copy(
        key = "outbox", seq = 0, senderId = sample.me.userId, senderName = sample.me.name, own = true,
        body = Body.Text("Sending"), replyTo = null, status = Status.Sending,
    )
    private val reads = CopyOnWriteArrayList<Long>()
    private val talk = object : TalkService by sample {
        override val events = MutableSharedFlow<TalkEvent>(extraBufferCapacity = 8)
        override fun messages(roomId: Long, beforeSeq: Long?, limit: Int): List<Message> = rows + pending
        override suspend fun readVisible(roomId: Long, seq: Long) { reads += seq }
    }

    @Test fun only_numbered_bubbles_in_the_uncovered_chat_are_read() = Shots.guard("visible-receipt") {
        val times = Times(ZoneOffset.UTC) { incoming.sentAtMs }
        lateinit var chat: ChatModel
        compose.setContent {
            chat = viewModel { ChatModel(talk, times, room) }
            TalkTheme("#1D635C") {
                ChatScreen(chat, times, Pictures { null }, { emptyList() }, true, {}, {}, {}, {}, true)
            }
        }
        compose.untilStill("msg:outbox")
        compose.onNodeWithTag("msg:line-40").assertIsDisplayed()
        compose.waitUntil(5_000) { 40L in reads }
        assertTrue("pending send has no receipt", reads.all { it > 0 })

        Shots.shot("visible-pending")
        compose.onNodeWithTag("messages").performScrollToIndex(30)
        compose.untilStill("msg:line-11")
        compose.onNodeWithTag("msg:line-40").assertDoesNotExist()
        // The list stops at its oldest row. A tall screen can still
        // show several newer lines below 11 when that happens.
        Shots.shot("visible-oldest")
        Shots.note("reads", "oldest page: $reads")
        compose.waitUntil(5_000) { (reads.lastOrNull() ?: 0L) in 1L..39L }
        compose.onNodeWithTag("msg:line-${reads.last()}").assertIsDisplayed()

        // In the middle there is enough history above line 26 to put
        // it at the foot on both devices. Require that exact receipt.
        compose.onNodeWithTag("messages").performScrollToIndex(15)
        compose.untilStill("msg:line-26")
        compose.onNodeWithTag("msg:line-26").assertIsDisplayed()
        compose.onNodeWithTag("msg:line-40").assertDoesNotExist()
        Shots.shot("visible-middle")
        Shots.note("reads", "middle: $reads")
        compose.waitUntil(5_000) { reads.lastOrNull() == 26L }
        compose.runOnIdle {
            reads.clear()
            rows.add(incoming.copy(key = "line-41", seq = 41, body = Body.Text("Later"), replyTo = null))
            talk.events.tryEmit(TalkEvent.RoomChanged(room))
        }
        compose.untilStill("msg:line-26")
        compose.onNodeWithTag("msg:line-41").assertDoesNotExist()
        assertTrue("later bubble is still off screen", reads.none { it >= 41 })
        compose.runOnIdle { chat.find("") }
        compose.until("find-bar")
        compose.onNodeWithTag("messages").performScrollToIndex(0)
        compose.untilStill("msg:outbox")
        assertTrue("the find overlay suspends receipts", 41L !in reads)
        Shots.note("reads", "covered: $reads")
        compose.runOnIdle { chat.find(null) }
        compose.untilStill("msg:outbox")
        compose.onNodeWithTag("msg:line-41").assertIsDisplayed()
        compose.waitUntil(5_000) { 41L in reads }
        Shots.note("reads", "uncovered: $reads")
        Shots.shot("visible-new")
    }
}
