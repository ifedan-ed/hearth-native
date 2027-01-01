package com.danvics.hearth.copilot

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.CopilotAttachment
import com.danvics.hearth.core.CopilotCardKind
import com.danvics.hearth.core.CopilotQuestion
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.CopilotFolder
import com.danvics.hearth.core.CopilotInterface
import com.danvics.hearth.core.CopilotThread
import com.danvics.hearth.core.CopilotPart
import com.danvics.hearth.core.CopilotSteps
import com.danvics.hearth.core.CopilotSummaryRow
import com.danvics.hearth.testCore
import kotlinx.coroutines.CompletableDeferred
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

    /** Return and the button both ask the model before clearing the field. */
    @Test
    fun onlyAnAcceptedQuestionClearsTheField() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val uploaded = CompletableDeferred<Unit>()
            val finish = CompletableDeferred<Unit>()
            val sent = mutableListOf<CopilotQuestion>()
            val delayed = object : CopilotInterface by core.copilot() {
                override suspend fun upload(path: String, name: String, mime: String): CopilotAttachment {
                    uploaded.await()
                    return CopilotAttachment(7L, name, "picture")
                }
                override suspend fun send(chat: Long, q: CopilotQuestion): Nothing {
                    sent += q
                    finish.await()
                    throw CoreException.Offline()
                }
            }
            val m = onMain { CopilotModel(delayed) }
            val copy = tmp.newFile("photo.jpg")
            try {
                until { onMain { m.prefs.models.any { it.name == "small" && !it.vision } } }
                onMain {
                    m.newChat()
                    m.model = "small"
                    m.upload(copy, copy.name, "image/jpeg")
                    assertFalse(m.canSend("Question"))
                    assertFalse(m.send("Question"))
                    assertFalse(m.writing)
                }
                uploaded.complete(Unit)
                until { onMain { m.blind && m.uploading.isEmpty() } }
                onMain {
                    assertFalse(m.canSend("Question"))
                    assertFalse(m.send("Question"))
                    assertEquals(7L, m.attached.single().id)
                    assertTrue(sent.isEmpty())
                    m.model = "standard"
                    assertFalse(m.send("   "))
                    assertTrue(m.canSend("Question"))
                    assertTrue(m.send("Question"))
                    assertTrue(m.canSend("Next"))
                    assertTrue(m.send("Cancel"))
                    m.unqueue()
                    assertEquals("Cancel", m.recover(""))
                    assertTrue(m.send("Next"))
                    assertFalse(m.canSend("Keep this"))
                    assertFalse(m.send("Keep this"))
                    assertEquals("Next", m.queued)
                }
                until { onMain { sent.size == 1 } }
                assertEquals(listOf(7L), onMain { sent.single().attachments })
                finish.complete(Unit)
                until { onMain { !m.writing && m.returned == "Question" } }
                onMain {
                    // A refusal also returns the follow-up. It must
                    // never run after some other, later question.
                    assertEquals(null, m.queued)
                    assertEquals("Question", m.recover("Keep this"))
                    assertEquals("Next", m.recover(""))
                    assertEquals("Keep this", m.returned)
                    m.newChat()
                    assertEquals(null, m.returned)
                    assertEquals("Other", m.recover("Other"))
                }
            } finally {
                uploaded.complete(Unit)
                onMain { m.close() }
                finish.complete(Unit)
            }
        }
        Unit
    }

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
            // The chat list can finish refreshing while the open chat still
            // needs a retry. Arrange that order on every run.
            val api = core.copilot()
            val ready = CompletableDeferred<Unit>()
            val resume = CompletableDeferred<Unit>()
            val returned = CompletableDeferred<Unit>()
            val delayed = object : CopilotInterface by api {
                override suspend fun refreshFolders(): List<CopilotFolder> {
                    val result = api.refreshFolders()
                    ready.complete(Unit)
                    resume.await()
                    returned.complete(Unit)
                    return result
                }
            }
            val m = onMain { CopilotModel(delayed) }
            until { ready.isCompleted && onMain { m.chats.size } == 3 }
            val told = mutableListOf<CopilotModel.Notice.Failure>()
            val settled = mutableListOf<CopilotModel.Read>()
            val watching = launch(Dispatchers.Main) {
                m.notice.collect {
                    when (it) {
                        is CopilotModel.Notice.Failure -> told += it
                        is CopilotModel.Notice.Settled -> settled += it.read
                    }
                }
            }
            s.post("/standin/copilot", """{"unavailable":1}""")
            onMain { m.open(994) }
            // The failed read: still the chat open, nothing shown, and why.
            until { onMain { told.isNotEmpty() } }
            resume.complete(Unit)
            until { returned.isCompleted }
            assertEquals(994L, onMain { m.chat })
            assertTrue(onMain { m.turns.isEmpty() })
            assertEquals(0, onMain { settled.size })
            assertEquals(CopilotModel.Read.THREAD, onMain { told.single().read })
            onMain { m.failed("Upload failed"); m.open(994) }
            until { onMain { m.turns.isNotEmpty() && settled.size == 1 } }
            // Only the thread snackbar should disappear.
            assertEquals(CopilotModel.Notice.Failure("Upload failed"), onMain { told.last() })
            assertEquals(listOf(CopilotModel.Read.THREAD), onMain { settled.toList() })
            // Settled once: a later read with nothing told says nothing.
            onMain { m.refresh() }
            delay(500)
            assertEquals(1, onMain { settled.size })
            watching.cancel()
            onMain { m.close() }
        }
    }

    /** The chat and list can fail independently. Retrying a cached chat
     *  must not throw away the local turns or accept an older failure. */
    @Test
    fun offlineRetriesBelongToTheirOwnRead() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val api = core.copilot()
            val cached = api.refreshThread(994)
            val held = CompletableDeferred<Unit>()
            val resume = CompletableDeferred<Unit>()
            val finished = CompletableDeferred<Unit>()
            var listDown = true
            var visits = 0
            val delayed = object : CopilotInterface by api {
                override fun watch(): Nothing = throw CoreException.Offline()
                override suspend fun refreshChats(): Boolean {
                    if (listDown) throw CoreException.Offline()
                    return api.refreshChats()
                }
                override suspend fun refreshThread(id: Long): CopilotThread {
                    when (++visits) {
                        1, 4 -> throw CoreException.Offline()
                        2 -> {
                            held.complete(Unit)
                            resume.await()
                            finished.complete(Unit)
                            throw CoreException.Offline()
                        }
                    }
                    return api.refreshThread(id)
                }
            }
            val m = onMain { CopilotModel(delayed) }
            try {
                until { onMain { m.historyOffline } }
                onMain { m.open(994) }
                until { onMain { m.threadOffline } }
                val owner = onMain { m.composer }
                onMain {
                    assertTrue(m.historyOffline)
                    assertTrue(m.turns.isNotEmpty())
                    assertEquals(cached.turns, m.turns)
                    listDown = false
                    m.refresh()
                }
                until { onMain { !m.historyOffline } }
                onMain {
                    assertTrue(m.threadOffline)
                    m.retryThread(994)
                }
                until { held.isCompleted }
                onMain { m.retryThread(994) }
                until { onMain { !m.threadOffline } }
                resume.complete(Unit)
                until { finished.isCompleted }
                onMain {
                    assertFalse(m.offline)
                    assertEquals(owner, m.composer)
                    assertEquals(3, visits)
                    m.open(995)
                }
                until { onMain { m.threadOffline } }
                onMain {
                    m.newChat()
                    m.retryThread(995)
                    assertFalse(m.offline)
                    assertEquals(4, visits)
                }
            } finally {
                resume.complete(Unit)
                onMain { m.close() }
            }
        }
    }

    @Test
    fun aRetryReadsTheStoredHistoryBeforeTheOlderReplyReturns() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val api = core.copilot()
            val ready = CompletableDeferred<Unit>()
            val resume = CompletableDeferred<Unit>()
            val returned = CompletableDeferred<Unit>()
            val delayed = object : CopilotInterface by api {
                override suspend fun refreshChats(): Boolean {
                    if (ready.isCompleted) return false
                    check(api.refreshChats())
                    ready.complete(Unit)
                    resume.await()
                    returned.complete(Unit)
                    return true
                }
            }
            val m = onMain { CopilotModel(delayed) }
            until { ready.isCompleted }
            try {
                onMain { m.refresh() }
                until { onMain { m.chats.size == 3 } }
                val shown = onMain { m.listed }
                resume.complete(Unit)
                until { returned.isCompleted }
                assertEquals(shown, onMain { m.listed })
            } finally {
                resume.complete(Unit)
            }
        }
    }

    @Test
    fun closingDuringAnAnswerDiscardsItsQueue() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val ready = CompletableDeferred<Unit>()
            val resume = CompletableDeferred<Unit>()
            val returned = CompletableDeferred<Unit>()
            val delayed = object : CopilotInterface by core.copilot() {
                override suspend fun send(chat: Long, q: CopilotQuestion): Nothing {
                    ready.complete(Unit)
                    resume.await()
                    returned.complete(Unit)
                    throw CoreException.Offline()
                }
            }
            val m = onMain { CopilotModel(delayed) }
            until { onMain { m.chats.size == 3 } }
            onMain { m.open(994) }
            until { onMain { m.turns.isNotEmpty() } }
            onMain { m.send("One") }
            until { ready.isCompleted }
            try {
                onMain {
                    m.send("Two")
                    assertEquals("Two", m.queued)
                    m.delete(994)
                    m.undoDelete(994)
                    assertEquals(null, m.chat)
                    assertFalse(m.writing)
                    assertEquals(null, m.queued)
                }
            } finally {
                resume.complete(Unit)
            }
            until { returned.isCompleted }
            assertEquals(null, onMain { m.returned })
        }
    }

    @Test
    fun twoAttachmentsFinishingInReverseOrderAreBothKept() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val ready = CompletableDeferred<Unit>()
            val resume = CompletableDeferred<Unit>()
            val delayed = object : CopilotInterface by core.copilot() {
                override suspend fun attach(file: Long): CopilotAttachment {
                    if (file == 7L) {
                        ready.complete(Unit)
                        resume.await()
                    }
                    return CopilotAttachment(file, "Photo-$file.jpg", "picture")
                }
            }
            val m = onMain { CopilotModel(delayed) }
            onMain { m.newChat(); m.attach(7) }
            until { ready.isCompleted }
            onMain { m.attach(8) }
            until { onMain { m.attached.size == 1 } }
            resume.complete(Unit)
            until { onMain { m.attached.any { it.id == 7L } } }
            assertEquals(listOf(7L, 8L), onMain { m.attached.map { it.id }.sorted() })
        }
    }

    @Test
    fun aFinishedUploadIsReleasedIfItsComposerWasClosed() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val ready = CompletableDeferred<Unit>()
            val resume = CompletableDeferred<Unit>()
            val removed = mutableListOf<Long>()
            val delayed = object : CopilotInterface by core.copilot() {
                override suspend fun upload(path: String, name: String, mime: String): CopilotAttachment {
                    ready.complete(Unit)
                    resume.await()
                    return CopilotAttachment(9L, name, "picture")
                }
                override suspend fun unattach(id: Long) { removed += id }
            }
            val m = onMain { CopilotModel(delayed) }
            val copy = tmp.newFile("photo.jpg")
            onMain { m.newChat(); m.upload(copy, copy.name, "image/jpeg") }
            until { ready.isCompleted }
            // Both new chats have id 0, but each has its own attachments.
            onMain { m.newChat() }
            assertTrue(onMain { m.uploading.isEmpty() })
            resume.complete(Unit)
            until { !copy.exists() }
            assertTrue(onMain { m.attached.isEmpty() })
            assertEquals(listOf(9L), onMain { removed.toList() })
        }
    }

    @Test
    fun aRefusedQuestionDoesNotEnterAnotherComposer() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val ready = CompletableDeferred<Unit>()
            val resume = CompletableDeferred<Unit>()
            val refused = CompletableDeferred<Unit>()
            val delayed = object : CopilotInterface by core.copilot() {
                override suspend fun send(chat: Long, q: CopilotQuestion): Nothing {
                    ready.complete(Unit)
                    resume.await()
                    refused.complete(Unit)
                    throw CoreException.Offline()
                }
            }
            val m = onMain { CopilotModel(delayed) }
            onMain { m.newChat(); m.send("Question in the first chat") }
            until { ready.isCompleted }
            onMain { m.newChat() }
            resume.complete(Unit)
            until { refused.isCompleted }
            assertEquals(null, onMain { m.returned })
            assertFalse(onMain { m.writing })
            onMain { m.close() }
        }
    }

    /** A reply to a chat left behind belongs to that chat alone. */
    @Test
    fun aSlowOpenCannotFillANewChat() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val api = core.copilot()
            val ready = CompletableDeferred<Unit>()
            val resume = CompletableDeferred<Unit>()
            val returned = CompletableDeferred<Unit>()
            val delayed = object : CopilotInterface by api {
                override suspend fun refreshThread(id: Long): CopilotThread {
                    val result = api.refreshThread(id)
                    check(result.turns.isNotEmpty())
                    ready.complete(Unit)
                    resume.await()
                    returned.complete(Unit)
                    return result
                }
            }
            val m = onMain { CopilotModel(delayed) }
            until { onMain { m.chats.size } == 3 }
            onMain { m.open(994) }
            until { ready.isCompleted }
            onMain { m.newChat() }
            resume.complete(Unit)
            until { returned.isCompleted }
            assertEquals(0L, onMain { m.chat })
            assertTrue(onMain { m.turns.isEmpty() })
            assertEquals("", onMain { m.title })
            onMain { m.close() }
        }
    }
}
