package com.danvics.hearth

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.goTo
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.TaskSortArg
import com.danvics.hearth.core.TaskViewArg
import com.danvics.hearth.shortcuts.AppShortcuts
import com.danvics.hearth.tasks.TasksModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Tasks, native, signed in as demo against the stand-in's tasks: Today
 * from Home (phones) or the sidebar (tablets), the views, quick add with
 * a date read by Hearth, a task completed, one moved into another
 * section from its sheet, a task added with the network down and synced
 * once it is back, a task added on the web arriving live, and the
 * launcher's New task. Every screen is kept (phone and tablet, light,
 * dark, large text).
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class TasksFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    /** The task row [summary], scrolled to and waited for. */
    private fun ComposeTestRule.task(summary: String) = waitFor("task-$summary") {
        if (onAllNodes(hasTestTag("task:$summary")).fetchSemanticsNodes().isNotEmpty()) return@waitFor true
        runCatching { onNodeWithTag("task-rows").performScrollToNode(hasTestTag("task:$summary")) }
        false
    }

    private fun gone(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isEmpty()

    private fun shown(tag: String) = !gone(tag)

    /** A view picked: from the pane beside (tablets) or over the list (phones). */
    private fun view(tag: String) {
        if (gone(tag)) compose.onNodeWithTag("task-views-open").performClick()
        compose.until(tag)
        compose.onNodeWithTag(tag).performClick()
        compose.until("tasks")
    }

    /** A line typed into quick add and added with the keyboard's action. */
    private fun quickAdd(line: String, read: Boolean) {
        compose.onNodeWithTag("quick-add").performClick()
        compose.onNodeWithTag("quick-add").performTextInput(line)
        if (read) compose.until("quick-reading")
        compose.onNodeWithTag("quick-add").performImeAction()
    }

    /** Takes the last change back from its bar. */
    private fun undo() {
        waitFor("undo") { compose.onAllNodes(hasText("Undo")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(hasText("Undo")).performClick()
    }

    @Test
    fun tasksQuickAddCompleteMoveOffline() {
        val core = Device.services().hearth
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            // Phones: Home's row (the bar keeps its four places); tablets: the sidebar.
            val wide = compose.onAllNodes(hasTestTag("nav:tasks")).fetchSemanticsNodes().isNotEmpty()
            compose.goTo(if (wide) "nav:tasks" else "home-tasks")
            compose.until("tasks")
            compose.task("Pay rent")
            compose.until("group:Overdue")
            Device.shot("tasks-today")
            Timings.last(TasksModel.LIST_SPAN)?.let { Device.record("tasks-list-first-rows-debug", it) }

            // Ticked: it leaves, the ring has moved; Undo brings it back.
            compose.task("Call the bank")
            compose.onNodeWithTag("check:Call the bank").performClick()
            waitFor("ticked") { gone("task:Call the bank") }
            Device.shot("tasks-ticked")
            undo()
            compose.task("Call the bank")
            // Swiped towards the start it is put off to tomorrow, the day
            // named under the finger.
            compose.onNodeWithTag("task:Call the bank").performTouchInput { down(centerRight); repeat(8) { moveBy(Offset(-width * 0.06f, 0f)) } }
            Device.shot("tasks-swipe")
            compose.onNodeWithTag("task:Call the bank").performTouchInput { up() }
            waitFor("put-off") { gone("task:Call the bank") }
            undo()
            compose.task("Call the bank")
            // A heading folds its rows away and brings them back.
            compose.onNodeWithTag("group:Overdue").performClick()
            waitFor("folded") { gone("task:Pay rent") }
            compose.onNodeWithTag("group:Overdue").performClick()
            compose.task("Pay rent")

            // Several added in a row, the keyboard up and the caret kept:
            // each new row comes into sight at once (none scrolled to).
            compose.onNodeWithTag("quick-add").performClick()
            for (n in 1..10) {
                compose.onNodeWithTag("quick-add").performTextInput("Line $n")
                compose.onNodeWithTag("quick-add").performImeAction()
                waitFor("in-sight-$n") { shown("task:Line $n") }
                compose.onNodeWithTag("task:Line $n").assertIsDisplayed()
            }
            // The keyboard put away and brought back: the list stays at its
            // foot, the last rows in sight (not covered by the keyboard).
            keyboard(it, false)
            compose.onNodeWithTag("quick-add").performClick()
            keyboard(it, true)
            waitFor("foot-kept") { shown("task:Line 10") }
            compose.onNodeWithTag("task:Line 10").assertIsDisplayed()

            // The views and lists.
            if (!wide) {
                compose.onNodeWithTag("task-views-open").performClick()
                compose.until("task-views")
                compose.until("view:list:Errands")
                Device.shot("tasks-views")
            }
            view("view:inbox")
            compose.task("Call the bank")

            // Quick add with a date: Hearth reads it as it is typed, shown
            // highlighted; the task shows at once, due tomorrow.
            compose.onNodeWithTag("quick-add").performClick()
            compose.onNodeWithTag("quick-add").performTextInput("Call Ada tomorrow 9am p1")
            compose.until("quick-reading")
            Device.shot("tasks-quick-add")
            compose.onNodeWithTag("quick-add").performImeAction()
            compose.task("Call Ada")
            Device.shot("tasks-added")
            val ada = core.tasksView(TaskViewArg.Upcoming, TaskSortArg.MANUAL, false, System.currentTimeMillis(), 0).groups.flatMap { it.rows }.first { it.summary == "Call Ada" }
            assertEquals(1, ada.due?.dayOffset)
            assertEquals(1.toUByte(), ada.priority)
            // Into another list and section, by its words.
            quickAdd("Buy milk #Errands /Shops", read = true)

            // Completed: it leaves the open rows; Hearth has it done.
            compose.task("Call Ada")
            compose.onNodeWithTag("check:Call Ada").performClick()
            waitFor("completed") { gone("task:Call Ada") }

            // Moved into another section from its sheet.
            // A view opens at its top, whatever the last one's scroll (the
            // Inbox's was at its foot after the adds).
            view("view:list:Errands")
            compose.until("group:Shops")
            compose.onNodeWithTag("group:Shops").assertIsDisplayed()
            compose.task("Buy milk")
            compose.task("Buy stamps")
            compose.onNodeWithTag("task:Buy stamps").performClick()
            compose.until("task-sheet")
            Device.shot("tasks-sheet")
            compose.onNodeWithTag("sheet-section").performScrollTo().performClick()
            compose.until("section-to:Phone")
            compose.onNodeWithTag("section-to:Phone").performClick()
            waitFor("section-picked") { gone("section-sheet") }
            // Back closes the task's sheet. The section picker leaves the
            // tree before its window has gone, and a Back sent in between
            // goes to that window (the test machine's phone, 2026-12-11: the task's
            // sheet stayed open with the section picked); so Back is sent
            // again, while the sheet is still open, at most twice more.
            for (attempt in 0 until 3) {
                Device.readShell("input keyevent 4")
                val closed = runCatching { compose.waitUntil(3_000) { gone("task-sheet") } }.isSuccess
                if (closed) break
            }
            waitFor("sheet-closed") { gone("task-sheet") }
            compose.task("Buy stamps")
            // The list regroups as the section is picked (the core's store
            // is written and the view read again at once), but the sheet
            // closing gives quick add its focus back and the keyboard comes
            // up: the list shrinks and, being at its end, is kept at its
            // foot, so it moves for a few frames. Both places are read from
            // one frame; two reads could straddle that move.
            val at = topsInOneFrame("group:Phone", "task:Buy stamps")
            if (at.getValue("task:Buy stamps") <= at.getValue("group:Phone")) {
                Device.shot("failed-section-moved")
                throw AssertionError("Buy stamps under Phone: $at")
            }
            Device.shot("tasks-sections")
            // Every change reached Hearth (the run loop sends as they are made).
            waitFor("sent") { core.tasksWaiting() == 0u }
            val (_, all) = Device.web("GET", "/api/v1/tasks")
            assertTrue(all.contains("\"summary\":\"Buy stamps\"") && Regex("\"section\":\"Phone\"[^}]*\"summary\":\"Buy stamps\"|\"summary\":\"Buy stamps\"[^}]*\"section\":\"Phone\"").containsMatchIn(all))
            assertTrue(Regex("\"status\":\"COMPLETED\"[^}]*\"summary\":\"Call Ada\"|\"summary\":\"Call Ada\"[^}]*\"status\":\"COMPLETED\"").containsMatchIn(all))

            // Added with Hearth out of reach: shown at once as typed, sent
            // and read by Hearth once it is back.
            Device.network(false)
            try {
                view("view:inbox")
                quickAdd("Pick up parcel tomorrow", read = false)
                compose.task("Pick up parcel tomorrow")
                Device.shot("tasks-offline-add")
                assertEquals(1u, core.tasksWaiting())
            } finally {
                Device.network(true)
            }
            // The run loop tries again on its own (2 s, then longer).
            waitFor("synced") { core.tasksWaiting() == 0u && shown("task:Pick up parcel") }
            assertTrue(Device.web("GET", "/api/v1/tasks").second.contains("\"summary\":\"Pick up parcel\""))

            // Added on the web: here live.
            Device.web("POST", "/standin/tasks/web-add", """{"summary":"From the web","list":501}""")
            compose.task("From the web")
            Device.shot("tasks-inbox")
            Device.screencap("tasks")

            // The address and steps for another tasks app.
            compose.onNodeWithTag("tasks-more").performClick()
            compose.until("tasks-other-app")
            compose.onNodeWithTag("tasks-other-app").performClick()
            compose.until("other-app-address")
            compose.onNodeWithTag("other-app-address").assertTextEquals("${Device.origin}/remote.php/dav/")
            Device.shot("tasks-other-app")
            Device.readShell("input keyevent 4")
            waitFor("other-app-closed") { gone("other-app") }

            // The day's tasks all done.
            view("view:today")
            waitFor("day-done") {
                val now = System.currentTimeMillis()
                core.tasksView(TaskViewArg.Today, TaskSortArg.MANUAL, false, now, 0).groups.flatMap { g -> g.rows }
                    .forEach { r -> core.tasksComplete(r.id, true, true, now) }
                shown("tasks-none")
            }
            Device.shot("tasks-all-done")
        }
        // The launcher's New task, as a cold start: the Inbox, quick add focused.
        val ctx = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext
        val newTask = android.content.Intent(AppShortcuts.NEW_TASK)
            .setClass(ctx, com.danvics.hearth.app.MainActivity::class.java)
            .putExtra(com.danvics.hearth.app.LaunchOrigin.EXTRA, Device.origin)
        androidx.test.core.app.ActivityScenario.launch<com.danvics.hearth.app.MainActivity>(newTask).use {
            compose.until("quick-add")
            compose.task("From the web")
            Device.shot("tasks-new-task")
        }
    }

    /** Puts the keyboard away ([shown] false, as the system's own hide
     *  does) or waits for it to be up. */
    private fun keyboard(scenario: androidx.test.core.app.ActivityScenario<com.danvics.hearth.app.MainActivity>, shown: Boolean) {
        fun up(): Boolean {
            var v = false
            scenario.onActivity { a ->
                v = androidx.core.view.ViewCompat.getRootWindowInsets(a.window.decorView)
                    ?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) == true
            }
            return v
        }
        if (!shown) {
            scenario.onActivity { a ->
                androidx.core.view.WindowCompat.getInsetsController(a.window, a.window.decorView)
                    .hide(androidx.core.view.WindowInsetsCompat.Type.ime())
            }
        }
        waitFor(if (shown) "keyboard-up" else "keyboard-down") { up() == shown }
        compose.waitForIdle()
    }

    /** The tops of the nodes tagged [tags], all read from the same
     *  frame's semantics (one fetch), so a list moving under the test
     *  cannot put one read before the move and the other after it. */
    private fun topsInOneFrame(vararg tags: String): Map<String, Float> {
        val wanted = tags.map { hasTestTag(it) }.reduce { a, b -> a or b }
        val tops = compose.onAllNodes(wanted).fetchSemanticsNodes().associate { it.config[SemanticsProperties.TestTag] to it.boundsInRoot.top }
        assertEquals("one node each for ${tags.toList()}", tags.toSet(), tops.keys)
        return tops
    }

    /** Waits for [ok]; on a timeout the screen is kept as failed-[name]. */
    private fun waitFor(name: String, ok: () -> Boolean) {
        try {
            compose.waitUntil(WAIT) { ok() }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            Device.shot("failed-$name")
            throw AssertionError(name, e)
        }
    }
}
