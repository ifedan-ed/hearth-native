package com.danvics.hearth

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.copilot.below
import com.danvics.hearth.copilot.place
import com.danvics.hearth.copilot.rememberChatEnd
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The scroll to the chat's end when a turn has just been added and the
 * list on the screen does not hold it yet (the moment between the model's
 * change and the next frame): the chat stays at its end, it does not go to
 * the top of the turn before.
 */
@RunWith(AndroidJUnit4::class)
class ChatEndTest {
    @get:Rule val compose = createComposeRule()

    @Test fun aTurnAddedBeforeTheNextFrameLeavesTheChatAtItsEnd() {
        val list = LazyListState()
        var turns by mutableStateOf(listOf(1))
        lateinit var toEnd: suspend () -> Unit
        compose.setContent {
            // As the chat takes them: read here, so the list holds them
            // from the next frame on (read inside the list's own block,
            // it would hold them at once).
            val drawn = turns
            toEnd = rememberChatEnd(list, drawn.size)
            LazyColumn(state = list) {
                item(key = "older") {}
                items(drawn, key = { it }) { BasicText("Turn $it", Modifier.fillMaxWidth().height(4_000.dp)) }
            }
        }
        compose.runOnIdle { runBlocking { toEnd() } }
        val before = compose.runOnIdle { list.place }
        // One go on the main thread: no frame can come between the two.
        val after = compose.runOnIdle {
            turns = turns + 2
            runBlocking { toEnd() }
            list.place
        }
        assertTrue("the chat went from $before to $after, ${list.layoutInfo.below()} px of it below", after >= before)
        // With the new turn in the list, its foot is the end.
        compose.runOnIdle { runBlocking { toEnd() } }
        val (end, below) = compose.runOnIdle { list.place to list.layoutInfo.below() }
        assertTrue("the new turn's foot is not in view: $end, $below px below", end.index == 2 && below <= 1f)
    }
}
