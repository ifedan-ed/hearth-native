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
import kotlinx.coroutines.launch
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

    /** A photo taken attaches as a picked photo does (the same upload),
     *  named by the time it was taken to the second; the camera's file is
     *  gone after, and the question carries the picture. */
    @Test
    fun aPhotoTakenAttachesAsAPicture() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = onMain { CopilotModel(core.copilot(), onTaken = {}) }
            val shot = java.io.File(tmp.newFolder("camera"), "copilot-1.jpg")
            shot.writeBytes(byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xD9.toByte()))
            val name = DevicePick.takenName("Photo %s", java.time.LocalDateTime.of(2026, 12, 10, 9, 30, 12))
            assertEquals("Photo 2026-12-10 09.30.12.jpg", name)
            onMain { m.newChat() }
            onMain { m.upload(shot, name, "image/jpeg") }
            until { onMain { m.attached.size == 1 && m.uploading.isEmpty() } }
            val a = onMain { m.attached.single() }
            assertEquals(name, a.name)
            assertEquals("picture", a.kind)
            assertFalse("the camera's file is kept", shot.exists())

            onMain { m.send("What is in this?") }
            until { !onMain { m.writing } && (onMain { m.chat } ?: 0L) > 0L }
            assertEquals(listOf(name), onMain { m.turns.last().attachments.map { it.name } })
            assertTrue(onMain { m.attached.isEmpty() })
        }
    }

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

    /** Edit, answer again, the arrows, a branch, the queue; the history's
     *  folder, move, pin, search and archive, as the web does them. */
    @Test
    fun versionsBranchesQueueAndHistory() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = onMain { CopilotModel(core.copilot()) }
            until { onMain { m.chats.size } == 3 }
            onMain { m.newChat() }
            onMain { m.send("One") }
            // Asked while One is answered: it waits, then goes.
            onMain { m.send("Two") }
            assertEquals("Two", onMain { m.queued })
            until { onMain { m.turns.size == 2 && !m.writing && m.queued == null } }
            val first = onMain { m.turns[0].key }
            val second = onMain { m.turns[1].key }

            onMain { m.edit(second, "Two, again") }
            until { onMain { !m.writing && m.turns.last().question == "Two, again" } }
            val v = onMain { m.turns[1].versions }!!
            assertEquals(2u, v.of)
            assertEquals(second, v.prev)
            onMain { m.show(message = v.prev) }
            until { onMain { m.turns[1].question } == "Two" }

            onMain { m.again(first, "small") }
            until { onMain { !m.writing && m.turns.size == 1 } }
            val a = onMain { m.turns[0].answers }!!
            assertEquals(2u, a.of)
            onMain { m.show(run = a.prev) }
            until { onMain { m.turns.size } == 2 }

            onMain { m.branchFrom(first) }
            onMain { m.send("Other") }
            assertEquals(null, onMain { m.branching })
            until { onMain { !m.writing && m.turns.last().question == "Other" } }
            assertEquals(3u, onMain { m.turns[1].versions?.of })

            val chat = onMain { m.chat }!!
            onMain { m.addFolder("Garden") }
            until { onMain { m.folders.any { it.name == "Garden" } } }
            val garden = onMain { m.folders.first { it.name == "Garden" }.id }
            onMain { m.move(chat, garden) }
            until { onMain { m.chatsIn(garden).map { it.id } } == listOf(chat) }
            onMain { m.pin(chat, true) }
            until { onMain { m.pinned.any { it.id == chat } } }
            assertEquals(chat, m.search("other", false).first().chat.id)
            onMain { m.archive(chat, true) }
            until { onMain { m.chats.none { it.id == chat } } }
            assertEquals(chat, m.search("", true).first().chat.id)
            assertTrue(marked("a <<b>> c").toString() == "a b c")
        }
    }

    /** A chat whose read failed (Hearth restarting) shows nothing and
     *  says why; a tap on it again reads it again (it was a dead end: the
     *  chat counted as open), and the failure's snackbar is told to go
     *  once that read succeeds (it outlived the retry). */
    @Test
    fun aChatWhoseReadFailedIsReadAgainOnATap() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = onMain { CopilotModel(core.copilot()) }
            until { onMain { m.chats.size } == 3 }
            val told = mutableListOf<String>()
            var settled = 0
            val watching = launch(Dispatchers.Main) {
                launch { m.problem.collect { told += it } }
                m.settled.collect { settled++ }
            }
            s.post("/standin/copilot", """{"unavailable":1}""")
            onMain { m.open(994) }
            // The failed read: still the chat open, nothing shown, and why.
            until { onMain { told.isNotEmpty() } }
            assertEquals(994L, onMain { m.chat })
            assertTrue(onMain { m.turns.isEmpty() })
            assertEquals(0, onMain { settled })
            onMain { m.open(994) }
            until { onMain { m.turns.isNotEmpty() && settled == 1 } }
            // Settled once: a later read with nothing told says nothing.
            onMain { m.refresh() }
            delay(500)
            assertEquals(1, onMain { settled })
            watching.cancel()
        }
    }
}
