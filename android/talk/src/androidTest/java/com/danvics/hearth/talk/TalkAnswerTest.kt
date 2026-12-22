package com.danvics.hearth.talk

import android.content.Intent
import android.telecom.Connection
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.model.CallInvite
import com.danvics.hearth.talk.platform.Calls
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Who can make Talk join a call. The activity is the launcher's, open to
 * every app: an intent with a call's ids, as another app could send it,
 * opens the app and nothing more; only the ringing call's own Answer
 * (the token its notification carries) opens the call.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class TalkAnswerTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val ctx get() = InstrumentationRegistry.getInstrumentation().targetContext

    /** The sample chats, started with [extras] as any app could. */
    private fun samples(extras: Intent.() -> Unit): ActivityScenario<TalkActivity> {
        // A call outlives its screen: none from an earlier test.
        InstrumentationRegistry.getInstrumentation().runOnMainSync { Calls.hangUp(ctx) }
        return ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java).putExtra("hearth.talk.samples", true).apply(extras))
    }

    @Test
    fun anIntentWithACallsIdsJoinsNothing() {
        // What the activity took before: the call's ids and "answer".
        samples {
            putExtra("talk.call.answer", true).putExtra("talk.call.room", 1L).putExtra("talk.call.id", 7L)
                .putExtra("talk.call.name", "Ada Okafor").putExtra("talk.call.video", true)
        }.use { Shots.guard("answer-outside") {
            compose.until("row:Grace Bello")
            assertEquals(0, compose.onAllNodesWithTag("call").fetchSemanticsNodes().size)
            assertNull(Calls.connection.value)
        } }
        // A guessed token, with no call ringing.
        samples { putExtra(Calls.EXTRA_ANSWER, "guess") }.use { Shots.guard("answer-guess") {
            compose.until("row:Grace Bello")
            assertEquals(0, compose.onAllNodesWithTag("call").fetchSemanticsNodes().size)
            assertNull(Calls.connection.value)
        } }
    }

    @Test
    fun theRingingCallsOwnAnswerOpensIt() {
        samples {}.use { Shots.guard("answer-own") {
            compose.until("row:Grace Bello")
            Calls.incoming(ctx, CallInvite(callId = 7, roomId = 1, callerId = 2, callerName = "Ada Okafor", video = false))
            compose.waitUntil(20_000) { Calls.connection.value?.state == Connection.STATE_RINGING }
            val ringing = Calls.connection.value!!
            // A wrong token while it rings: still ringing, no call.
            ctx.startActivity(Intent(ctx, TalkActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra(Calls.EXTRA_ANSWER, "guess"))
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            assertEquals(Connection.STATE_RINGING, ringing.state)
            assertEquals(0, compose.onAllNodesWithTag("call").fetchSemanticsNodes().size)
            // The notification's Answer: the call's own token.
            ctx.startActivity(Intent(ctx, TalkActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra(Calls.EXTRA_ANSWER, ringing.answerToken))
            // The intent pauses the screen for a moment, when it cannot be read.
            compose.untilBack("call")
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 10_000)
        } }
    }
}
