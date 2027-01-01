package com.danvics.hearth.notes

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.NoteFolderKind
import com.danvics.hearth.core.NoteGroup
import com.danvics.hearth.core.NoteRow
import com.danvics.hearth.core.NoteScopeArg
import com.danvics.hearth.core.NoteStamp
import com.danvics.hearth.platform.NotesEvents
import com.danvics.hearth.testCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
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
import java.time.Instant
import java.time.ZoneOffset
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
            val offset = ZoneOffset.ofHoursMinutes(5, 45)
            val clock = object : NotesModel.Clock {
                var millis = 0L
                override fun now() = millis
                override fun offsetMinutes(at: Long) = offset.totalSeconds / 60
            }
            val m = onMain { NotesModel(core, events, clock) }
            // Hearth's notes arrive behind the (empty) first read.
            until { onMain { m.count == 7 && m.rows.size == 7 } }
            // Groceries was changed 40 minutes before startup, possibly yesterday.
            // Read the same list on each side of its next local midnight.
            val changed = Instant.ofEpochMilli(onMain { m.rows.first().updatedMs })
            val midnight = changed.atOffset(offset).toLocalDate().plusDays(1)
                .atStartOfDay().toInstant(offset).toEpochMilli()
            suspend fun rowsAt(millis: Long) = onMain {
                clock.millis = millis
                m.reload()
                m.rows
            }
            val rows = rowsAt(midnight - 1)
            assertEquals("Groceries", rows.first().title)
            val groups = NoteText.groups(rows)
            assertEquals(NoteGroup.Today, groups.first().first)
            assertEquals(NoteStamp.TIME, rows.first().stamp)
            assertEquals(NoteGroup.Previous7, groups[1].first)
            // Headings for the months and years are the locale's words.
            val named = groups.map { NoteText.heading(it.first, { g -> g.toString() }, Locale.UK) }
            assertTrue(named.drop(3).all { it.first().isLetterOrDigit() })

            val after = rowsAt(midnight).first()
            assertEquals(rows.first().id, after.id)
            assertEquals(NoteGroup.Previous7, after.group)
            assertEquals(NoteStamp.WEEKDAY, after.stamp)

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

    /** Every tag with its count; a tag's pages; from an open note to them
     *  and back; one renamed on every page, its list following. */
    @Test
    fun tagsTheirPagesAndANewName() = runBlocking {
        StandIn().use { s ->
            val events = NotesEvents()
            val core = testCore(s.origin, tmp.root)
            core.notesObserve(events)
            core.signIn("demo", "demo")
            val m = onMain { NotesModel(core, events) }
            until { onMain { m.tags.size == 3 && m.count == 7 } }
            assertEquals(listOf("food" to 1, "home" to 2, "travel/lisbon" to 1), onMain { m.tags.map { it.tag to it.count.toInt() } })

            onMain {
                m.show(NoteScopeArg.Section(4102))
                m.openNote("p-recipes")
                m.leaveForTag("home", listed = true)
            }
            until { onMain { m.count == 2 && m.loadingTag == null } }
            assertEquals(setOf("p-gift", "p-recipes"), onMain { m.rows.map { it.id }.toSet() })
            assertEquals("#home", onMain { m.scopeName })
            assertEquals(true, onMain { m.backToNote() })
            assertEquals("p-recipes" to NoteScopeArg.Section(4102), onMain { m.open to m.scope })
            assertEquals(null, onMain { m.backToNote() })

            onMain { m.show(NoteScopeArg.Tag("home")) }
            assertEquals(1, onMain { m.tagJoined("home", "food") }?.count?.toInt())
            val said = async(Dispatchers.Main) { m.tagRenamed.first() }
            onMain { m.renameTag("home", "house") }
            val (from, done) = withTimeout(15_000) { said.await() }
            assertEquals("home" to 2, from to done.changed.toInt())
            until { onMain { m.tags.map { it.tag } == listOf("food", "house", "travel/lisbon") } }
            assertEquals(NoteScopeArg.Tag("house") to 2, onMain { m.scope to m.count })
        }
    }

    @Test
    fun pagingTravelWhileTheSwipeIsReachingTheStore() = runBlocking {
        StandIn().use { s ->
            val events = NotesEvents()
            val real = testCore(s.origin, tmp.root)
            real.notesObserve(events)
            real.signIn("demo", "demo")
            val started = CompletableDeferred<Unit>()
            val resume = CompletableDeferred<Unit>()
            val core = object : HearthInterface by real {
                override suspend fun notesDelete(id: String) {
                    started.complete(Unit)
                    resume.await()
                    real.notesDelete(id)
                }
            }
            val m = onMain { NotesModel(core, events) }
            until { onMain { m.rows.size == 7 } }
            onMain { m.show(NoteScopeArg.Section(4102)) }
            assertEquals(listOf("p-weekend", "p-recipes"), onMain { m.rows.map { it.id } })
            onMain { m.delete(m.rows.first()) }
            val pages = try {
                withTimeout(15_000) { started.await() }
                onMain {
                    // The short list is already near the end. Compose requests
                    // more after the swipe and again after an older list event.
                    m.more()
                    val first = m.rows.map { it.id }
                    m.reload()
                    m.more()
                    first to m.rows.map { it.id }
                }
            } finally {
                resume.complete(Unit)
            }
            until { real.notesRow("p-weekend", 0, 0) == null && onMain { m.count == 1 } }
            assertEquals(listOf("p-recipes"), pages.first)
            assertEquals(listOf("p-recipes"), pages.second)
            assertEquals(listOf("p-recipes"), onMain { m.rows.map { it.id } })
        }
    }

    @Test
    fun pagingAcrossADeleteAndAnEarlierInsertKeepsTheStoresOrder() = runBlocking {
        StandIn().use { s ->
            val real = testCore(s.origin, tmp.root)
            real.signIn("demo", "demo")
            real.notesRefresh()
            val example = real.notesList(NoteScopeArg.All, 1u, 0u, 0, 0).single()
            val store = (0 until 2 * NotesModel.PAGE + 5).map { example.copy(id = "p$it") }.toMutableList()
            val resume = CompletableDeferred<Unit>()
            val core = object : HearthInterface by real {
                override suspend fun notesRefresh() = Unit
                override suspend fun notesDelete(id: String) = resume.await()
                override fun notesCount(scope: NoteScopeArg) = store.size.toUInt()
                override fun notesList(
                    scope: NoteScopeArg, limit: UInt, offset: UInt, nowMs: Long, utcOffsetMin: Int,
                ): List<NoteRow> = store.drop(offset.toInt()).take(limit.toInt())
            }
            val m = onMain { NotesModel(core, NotesEvents()) }
            try {
                onMain {
                    assertEquals(NotesModel.PAGE, m.rows.size)
                    m.delete(m.rows.first())
                    m.more()
                    assertEquals(store.drop(1).take(m.rows.size), m.rows)
                    assertTrue(m.rows.size > NotesModel.PAGE)
                    store.removeAt(0)
                    m.reload()
                    // A change reached the store before its event reached the list.
                    store.add(0, example.copy(id = "new"))
                    m.more()
                    assertEquals(store, m.rows)
                }
            } finally {
                resume.complete(Unit)
            }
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

    @Test
    fun aLinkSavedBeforeSwitchingToNotesReplacesTheHostWithItsTitle() = runBlocking {
        StandIn().use { s ->
            val events = NotesEvents()
            val core = testCore(s.origin, tmp.root)
            core.notesObserve(events)
            core.signIn("demo", "demo")
            val m = onMain { NotesModel(core, events) }
            until { onMain { m.count } == 7 }
            val url = "${s.origin}/standin/link"
            onMain {
                m.capture(CaptureDraft(text = url))
                m.reload() // The shell reads the local list on the Notes tab tap.
                m.show(NoteScopeArg.All)
            }
            until {
                onMain { m.rows }.any { it.title == "Autumn walk in the hills" && !it.id.startsWith("local-") }
            }
            val link = onMain { m.rows }.single { it.snippet.contains(url) }
            assertEquals("Autumn walk in the hills", link.title)
            assertTrue(onMain { m.inInbox(link) })
        }
    }

    @Test
    fun notebooksAndSectionsMadeRenamedMovedAndDeleted() = runBlocking {
        StandIn().use { s ->
            val events = NotesEvents()
            val core = testCore(s.origin, tmp.root)
            core.notesObserve(events)
            core.signIn("demo", "demo")
            val m = onMain { NotesModel(core, events) }
            until { onMain { m.books }.size == 2 }
            fun tree() = m.books.map { b -> b.name + ": " + b.sections.joinToString { it.name } }

            // What each folder allows, and where it can go.
            val travel = NoteFolder(NoteFolderKind.SECTION, 4102, "Travel")
            assertEquals(FolderActions(rename = true, move = true, delete = true), onMain { m.actions(travel) })
            assertEquals(
                listOf(FolderPlace(0, "", false), FolderPlace(4101, "Notes", true)),
                onMain { m.places(travel) },
            )
            assertEquals(FolderActions(rename = true, delete = true), onMain { m.actions(NoteFolder(NoteFolderKind.SECTION, 4103, "Meetings")) })

            // Made, renamed, moved: on the device at once, then on Hearth.
            onMain { m.createNotebook("Garden", diary = false) }
            until { onMain { tree() }.contains("Garden: General") }
            onMain { m.rename(travel, "Trips") }
            until { onMain { tree() }.contains("Personal: Notes, Trips") }
            onMain { m.move(NoteFolder(NoteFolderKind.SECTION, 4102, "Trips"), 0) }
            until { onMain { tree() }.contains("Personal: Trips, Notes") }

            // A name taken: Hearth's words.
            val said = async(Dispatchers.Main) { withTimeout(15_000) { m.problem.first() } }
            onMain { m.createNotebook("Work", diary = false) }
            assertEquals("Something with this name is already there", said.await())

            // The folder shown deleted: the list shows every note.
            onMain { m.show(NoteScopeArg.Section(4103)) }
            onMain { m.delete(NoteFolder(NoteFolderKind.NOTEBOOK, 4002, "Work")) }
            until { onMain { m.scope } == NoteScopeArg.All }
            assertEquals(listOf("Personal: Trips, Notes", "Garden: General"), onMain { tree() })
            core.notesRefresh()
            assertEquals(listOf("Personal: Trips, Notes", "Garden: General"), onMain { m.reload(); tree() })
        }
    }

    @Test
    fun aFolderMadeOfflineFollowsHearthsId() = runBlocking {
        StandIn().use { s ->
            val events = NotesEvents()
            val core = testCore(s.origin, tmp.root)
            core.notesObserve(events)
            core.signIn("demo", "demo")
            val m = onMain { NotesModel(core, events) }
            until { onMain { m.books }.size == 2 }
            s.network(false)
            onMain { m.createSection(4002, "Plans") }
            until { onMain { m.books }.any { b -> b.sections.any { it.name == "Plans" } } }
            val placeholder = onMain { m.books }.flatMap { it.sections }.first { it.name == "Plans" }.id
            assertTrue(placeholder < 0)
            onMain { m.show(NoteScopeArg.Section(placeholder)) }
            assertEquals("Plans", onMain { m.scopeName })
            s.network(true)
            core.notesRefresh()
            until { (onMain { m.scope } as? NoteScopeArg.Section)?.id?.let { it > 0 } == true }
            assertEquals("Plans", onMain { m.scopeName })
        }
    }
}
