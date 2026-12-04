package com.danvics.hearth.aloud

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.BookKind
import com.danvics.hearth.core.SpeechSettings
import com.danvics.hearth.testCore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Read aloud's run over the core against the stand-in's book, with an
 *  engine that says each piece when told to. */
class ReadAloudPlayerTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    /** What was said, and the piece being said's end, by hand. */
    private class HandEngine : SpeechEngine {
        val said = mutableListOf<String>()
        var config: Triple<String, String, Double>? = null
        @Volatile var done: (() -> Unit)? = null
        var stops = 0

        override fun configure(language: String, voice: String, speed: Double) {
            config = Triple(language, voice, speed)
        }

        override fun speak(text: String, onDone: () -> Unit) {
            synchronized(said) { said += text }
            done = onDone
        }

        override fun stop() {
            stops++
            done = null
        }

        override fun shutdown() {}

        fun finish() = done?.also { done = null }?.invoke()
    }

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(15_000) {
        while (!ok()) delay(20)
    }

    @Test
    fun readsFromTheWordsOnScreenOnThroughTheChapters() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.readerRefresh()
            val id = core.readerItems().first { it.kind == BookKind.EPUB }.fileId
            val book = core.readerOpen(id)
            core.readerChapterReady(id, 1)
            core.readerSetSpeech(SpeechSettings("", 1.5))
            // The first words on screen, as Readium gives them: the paragraph.
            val offset = core.readerLocate(id, 1, "", "She stood and watched it for a long time. The flame did not flicker, although the wind came hard off the water.", 0.4)!!
            val engine = HandEngine()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
            val p = withContext(Dispatchers.Main) { ReadAloudPlayer(core, id, book.title, book.author, book.language, engine, scope) }
            withContext(Dispatchers.Main) { p.start(1, offset) }
            until { synchronized(engine.said) { engine.said.isNotEmpty() } }
            // It starts with the sentence on screen, in the book's language at the speed set.
            assertEquals("She stood and watched it for a long time.", engine.said[0])
            assertEquals(Triple("en", "", 1.5), engine.config)
            assertTrue(p.state.value.playing)
            assertEquals(1L, p.state.value.piece!!.chapter)

            // Said: the next follows.
            val first = p.state.value.piece!!
            withContext(Dispatchers.Main) { engine.finish() }
            until { synchronized(engine.said) { engine.said.size } == 2 }
            assertTrue(engine.said[1].startsWith("The flame did not flicker"))
            assertTrue(p.state.value.piece!!.start > first.start)

            // Paused: nothing more; played again: the same piece again.
            withContext(Dispatchers.Main) { p.pause() }
            assertFalse(p.state.value.playing)
            withContext(Dispatchers.Main) { p.play() }
            until { synchronized(engine.said) { engine.said.size } == 3 }
            assertEquals(engine.said[1], engine.said[2])

            // Back one piece, then on to the chapter's end and into the
            // next chapter of the reading order (Two; the note outside it
            // is not read).
            withContext(Dispatchers.Main) { p.previous() }
            until { p.state.value.piece?.start == first.start }
            var guard = 0
            while (p.state.value.piece?.chapter == 1L && guard++ < 200) {
                val before = synchronized(engine.said) { engine.said.size }
                withContext(Dispatchers.Main) { engine.finish() }
                until { synchronized(engine.said) { engine.said.size } > before || p.state.value.ended }
            }
            assertEquals(3L, p.state.value.piece!!.chapter)
            // Chapter Two from its start: its heading, and the first
            // sentence after it (one piece, or two when the heading is
            // a piece of its own).
            var said = synchronized(engine.said) { engine.said.last() }
            assertTrue(said, said.startsWith("Two: The Lamp"))
            if (!said.contains("On the third night")) {
                val heard = synchronized(engine.said) { engine.said.size }
                withContext(Dispatchers.Main) { engine.finish() }
                until { synchronized(engine.said) { engine.said.size } > heard }
                said = synchronized(engine.said) { engine.said.last() }
            }
            assertTrue(said, said.contains("On the third night"))

            // Stopped: no piece, and the engine quiet.
            withContext(Dispatchers.Main) { p.stop() }
            assertTrue(p.state.value.ended)
            assertEquals(null, p.state.value.piece)
            scope.cancel()
        }
    }
}
