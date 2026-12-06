package com.danvics.hearth.copilot

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.CopilotCardKind
import com.danvics.hearth.core.CopilotPart
import com.danvics.hearth.core.CopilotSteps
import com.danvics.hearth.core.CopilotSummaryRow
import com.danvics.hearth.testCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The Copilot's model over the core, against the stand-in's chats and
 *  its scripted answer (core/crates/standin/src/copilot.rs). */
class CopilotModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(20_000) {
        while (!ok()) delay(20)
    }

    private suspend fun <T> onMain(block: () -> T): T = withContext(Dispatchers.Main) { block() }

    @Test
    fun chatsStreamSettleAndSteps() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            var taken = 0
            val m = onMain { CopilotModel(core.copilot(), onTaken = { taken++ }) }
            // Hearth's three chats arrive behind the (empty) first read.
            until { onMain { m.chats.size } == 3 }
            assertTrue(onMain { m.chats.first().title }.startsWith("Make me a small interactive page"))

            // A kept chat opens with its turns.
            onMain { m.open(994) }
            until { onMain { m.turns.isNotEmpty() } }
            assertTrue(onMain { m.turns.last().parts.any { it is CopilotPart.Answer } })

            // A new chat: the line follows the steps while it streams, the
            // answer replaces it, and the chat is Hearth's when it ends.
            onMain { m.newChat() }
            onMain { m.send("Make a page that counts") }
            val lines = mutableListOf<String>()
            until {
                onMain { m.turns.lastOrNull()?.working }?.let { if (lines.lastOrNull() != it) lines += it }
                !onMain { m.writing }
            }
            assertTrue("the line showed the steps: $lines", lines.any { it.startsWith("Searching") || it.startsWith("Reading") })
            assertTrue(taken > 0)
            val chat = onMain { m.chat }
            assertNotNull(chat)
            assertTrue(chat!! > 0)
            val t = onMain { m.turns.last() }
            assertFalse(t.live)
            val answer = t.parts.filterIsInstance<CopilotPart.Answer>().single()
            assertEquals("Welcome.txt", answer.cited.single().title)
            assertEquals("/files/all/Welcome.txt", answer.cited.single().link)
            assertTrue(t.parts.any { it is CopilotPart.Card && it.card.kind == CopilotCardKind.PAGE })
            // The Summary never shows the failed web search.
            val titles = t.summary.filterIsInstance<CopilotSummaryRow.Step>().map { it.title }
            assertTrue(titles.isNotEmpty())
            assertTrue(titles.none { it.contains("web", ignoreCase = true) })
            // The page is a string, fetched with the session.
            val card = t.parts.filterIsInstance<CopilotPart.Card>().first().card
            assertTrue(m.page(card.key)!!.contains("<"))
            // The chat is in the list, and kept on the device.
            until { onMain { m.chats.size } == 4 }
            assertEquals(1, core.copilot().thread(chat)!!.turns.size)

            // Answer again replaces the turn.
            onMain { m.again(t.key) }
            until { !onMain { m.writing } }
            assertEquals(1, onMain { m.turns.size })

            // Show steps is kept on Hearth.
            onMain { m.setSteps(CopilotSteps.LISTED) }
            until { core.copilot().prefs().steps == CopilotSteps.LISTED }

            // Delete.
            onMain { m.delete(chat) }
            until { onMain { m.chats.size } == 3 }
            assertEquals(null, onMain { m.chat })
        }
    }
}
