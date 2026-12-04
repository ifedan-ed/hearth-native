package com.danvics.hearth.notes

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.NoteGroup
import com.danvics.hearth.core.NoteScopeArg
import com.danvics.hearth.platform.NotesEvents
import com.danvics.hearth.testCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.util.Locale

/** Notes' lists over the core, against the stand-in's notes. */
class NotesModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(15_000) {
        while (!ok()) delay(50)
    }

    private suspend fun <T> onMain(block: () -> T): T = withContext(Dispatchers.Main) { block() }

    @Test
    fun listsGroupsSearchAndActions() = runBlocking {
        StandIn().use { s ->
            val events = NotesEvents()
            val core = testCore(s.origin, tmp.root)
            core.notesObserve(events)
            core.signIn("demo", "demo")
            val m = onMain { NotesModel(core, events) }
            // Hearth's notes arrive behind the (empty) first read.
            until { onMain { m.count } == 7 }
            val rows = onMain { m.rows }
            assertEquals("Groceries", rows.first().title)
            val groups = NoteText.groups(rows)
            assertEquals(NoteGroup.Today, groups.first().first)
            assertEquals(NoteGroup.Previous7, groups[1].first)
            // Headings for the months and years are the locale's words.
            val named = groups.map { NoteText.heading(it.first, { g -> g.toString() }, Locale.UK) }
            assertTrue(named.drop(3).all { it.first().isLetterOrDigit() })

            // A section's notes; the folders' counts.
            onMain { m.show(NoteScopeArg.Section(4103)) }
            assertEquals(2, onMain { m.count })
            assertEquals("Meetings", onMain { m.scopeName })
            assertEquals(7, onMain { m.allCount })
            assertEquals(3, onMain { m.sectionCounts[4101] })
            onMain { m.show(NoteScopeArg.All) }

            // Search: the device's matches at once, Hearth's behind them.
            onMain { m.search("lisb") }
            assertEquals("Weekend in Lisbon", onMain { m.found }.first().title)
            onMain { m.search("tram") }
            until { onMain { m.found }.any { it.title == "Weekend in Lisbon" } }
            onMain { m.search(null) }

            // Pinned first.
            val recipes = onMain { m.rows }.first { it.title == "Recipes" }
            onMain { m.pin(recipes, true) }
            assertEquals("Recipes" to NoteGroup.Pinned, onMain { m.rows.first() }.let { it.title to it.group })

            // Moved, then deleted.
            onMain { m.move(recipes, 4103) }
            until { core.notesRow(recipes.id, 0, 0)?.sectionId == 4103L }
            // A read made while the core is still deleting it (the move's,
            // the core's word for the move) does not bring it back.
            onMain {
                m.delete(recipes)
                m.reload()
            }
            assertTrue(onMain { m.rows }.none { it.id == recipes.id })
            until { onMain { m.count } == 6 }

            // A new note opens at once, its id the device's.
            onMain { m.newNote() }
            until { onMain { m.open } != null }
            assertNotNull(onMain { m.fresh })
            assertEquals(onMain { m.open }, onMain { m.fresh })
        }
    }

    @Test
    fun aCaptureLandsInTheInbox() = runBlocking {
        StandIn().use { s ->
            val events = NotesEvents()
            val core = testCore(s.origin, tmp.root)
            core.notesObserve(events)
            core.signIn("demo", "demo")
            val m = onMain { NotesModel(core, events) }
            until { onMain { m.count } == 7 }
            val picture = tmp.newFile("Shelf.jpg").apply { writeBytes(byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 1, 2)) }
            onMain { m.capture(CaptureDraft(text = "Shelf brackets\nTwo of them", pictures = listOf(picture))) }
            // Listed, then on Hearth in the inbox Hearth made for it.
            until { onMain { m.rows }.any { it.title == "Shelf brackets" && !it.id.startsWith("local-") } }
            until { onMain { m.inbox } != 0L }
            val row = onMain { m.rows }.first { it.title == "Shelf brackets" }
            assertEquals(onMain { m.inbox }, row.sectionId)
            assertTrue(onMain { m.inInbox(row) })
            assertTrue("the picture is the core's now", !picture.exists())
        }
    }
}
