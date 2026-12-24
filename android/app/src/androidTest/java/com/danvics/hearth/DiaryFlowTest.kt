package com.danvics.hearth

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.goTo
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.notes.DiaryDays
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId

/**
 * The diary on the stand-in (whose account is in Lagos): made from New
 * notebook, today written in, a day made with no network and sent when it
 * is back, and a shared diary that may only be read.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class DiaryFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    @After fun online() = Device.network(true)

    private val today: LocalDate get() = LocalDate.now(ZoneId.of("Africa/Lagos"))

    private fun waitFor(name: String, ok: () -> Boolean) {
        try {
            compose.waitUntil(WAIT) { ok() }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            Device.shot("failed-$name")
            throw AssertionError(name, e)
        }
    }

    private fun shown(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    /** Brings [tag] of the diary's list into view. */
    private fun inList(tag: String) = waitFor("list-$tag") {
        if (shown(tag)) return@waitFor true
        runCatching { compose.onNodeWithTag("notes-rows").performScrollToNode(hasTestTag(tag)) }
        false
    }

    /** Presses a day of the calendar, scrolled into view: the calendar may
     *  stand half under the list's head. */
    private fun press(day: LocalDate) {
        inList("day:$day")
        compose.onNodeWithTag("day:$day").performScrollTo().performClick()
    }

    private fun toFolders() {
        if (shown("notes-folders")) compose.onNodeWithTag("notes-folders").performClick()
        compose.until("folders-new")
    }

    /** Back to the list on a phone; a tablet shows it beside the page. */
    private fun toList() {
        if (shown("note-back")) {
            Device.readShell("input keyevent 4")
            compose.waitForIdle()
            if (shown("note-back")) compose.onNodeWithTag("note-back").performClick()
        }
        compose.until("notes-list")
    }

    /** Whether the calendar marks [day] as having a page. */
    private fun marked(day: LocalDate) =
        compose.onAllNodes(hasTestTag("day:$day")).fetchSemanticsNodes().any { it.config.getOrNull(SemanticsProperties.StateDescription) != null }

    private fun write(words: String) {
        waitFor("field") { compose.onAllNodes(FIELD).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodes(FIELD).onFirst().performTextInput(words)
    }

    private fun onHearth(words: String) =
        Device.web("GET", "/api/v1/notes/search?q=" + java.net.URLEncoder.encode(words, "UTF-8")).second

    @Test
    fun aDiaryIsMadeAndWrittenIn() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.goTo("nav:notes")
            waitFor("notes") { shown("notes-folders-list") || shown("notes-panes") }
            toFolders()
            compose.onNodeWithTag("folders-new").performClick()
            compose.until("kind:diary")
            compose.onNodeWithTag("kind:diary").performClick()
            compose.onNodeWithTag("name-field").performTextInput("Diary")
            Device.shot("diary-new")
            compose.onNodeWithTag("name-ok").performClick()
            compose.until("diary-calendar")
            Device.shot("diary-empty")

            // Today, headed by its written date, and written in.
            val day = today
            compose.onNodeWithTag("diary-today").performClick()
            compose.until("note-day")
            compose.onNodeWithTag("note-day").assertTextContains(DiaryDays.written(day))
            write("Baked bread")
            Device.shot("diary-page")
            toList()
            inList("day:$day")
            waitFor("today marked") { marked(day) }
            waitFor("on Hearth") { onHearth("Baked bread").contains("\"title\":\"$day\"") }
            inList("note:$day")
            Device.shot("diary-list")

            // With no network: a day of the month before.
            val before = YearMonth.from(day).minusMonths(1).atDay(15)
            Device.network(false)
            inList("diary-previous")
            compose.onNodeWithTag("diary-previous").performClick()
            press(before)
            waitFor("the other day's page") {
                compose.onAllNodes(hasTestTag("note-day")).fetchSemanticsNodes().any { n ->
                    n.config.getOrNull(SemanticsProperties.Text).orEmpty().any { it.text == DiaryDays.written(before) }
                }
            }
            write("Written offline")
            toList()
            inList("day:$before")
            waitFor("offline day marked") { marked(before) }
            Device.shot("diary-offline")
            Device.network(true)
            press(before)
            waitFor("sent when back") { onHearth("Written offline").contains("\"title\":\"$before\"") }
            toList()

            // The folders: the diary first, one row.
            toFolders()
            compose.until("diary:Diary")
            Device.shot("diary-folders")
            compose.onNodeWithTag("folders-new").performClick()
            compose.until("name-field")
            assertTrue("a second diary is offered", !shown("kind:diary"))
        }
    }

    @Test
    fun aSharedDiaryOpensOnlyItsDays() {
        val day = today.withDayOfMonth(10)
        Device.web("POST", "/standin/notes/diary", """{"name": "Log", "readOnly": true, "pages": [["$day", "Left port"], ["Crew", "Ada"]]}""")
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.goTo("nav:notes")
            waitFor("notes") { shown("notes-folders-list") || shown("notes-panes") }
            toFolders()
            waitFor("the shared diary") {
                if (shown("diary:Log")) return@waitFor true
                runCatching { compose.onNodeWithTag("folders-rows").performScrollToNode(hasTestTag("diary:Log")) }
                false
            }
            compose.onNodeWithTag("diary:Log").performClick()
            compose.until("diary-calendar")
            assertTrue("Today is offered in a diary one may only read", !shown("diary-today"))
            compose.onNodeWithTag("day:${day.withDayOfMonth(11)}").assertIsNotEnabled()
            inList("note:Crew")
            Device.shot("diary-shared")
            press(day)
            compose.until("note-day")
            compose.onNodeWithTag("note-day").assertTextContains(DiaryDays.written(day))
        }
    }

    private companion object {
        val FIELD = SemanticsMatcher("tag starts with field:") { it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith("field:") == true }
    }
}
