package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.goTo
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A narrow tablet (a 7-inch one upright, 600 dp wide; the lane's
 * HN_ONLY=narrow): the sidebar is a rail of icons and every place has
 * the whole width beside it, laid out as on a phone. Files' list must
 * be wide enough to read a name: beside a full sidebar and the places'
 * column it was a few letters wide (Play's 7-inch screenshots,
 * 2026-12-03). Every place is kept as a picture. Skipped on any other
 * width.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class NarrowTabletTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        val width = InstrumentationRegistry.getInstrumentation().targetContext.resources.configuration.screenWidthDp
        assumeTrue("a narrow tablet only (600 to 699 dp wide), this is $width dp", width in 600..699)
        Device.signedOut()
        Device.resetStandin()
    }

    private fun shown(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    @Test
    fun everyPlaceHasTheWidthBesideTheRail() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.until("sidebar")
            val rail = compose.onNodeWithTag("sidebar").fetchSemanticsNode().boundsInRoot.width
            Device.shot("narrow-home")

            // Files: chips for the places, the list across the place.
            compose.goTo("nav:files")
            compose.until("places")
            compose.row("Documents")
            val root = InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics.widthPixels.toFloat()
            val list = compose.onNodeWithTag("row:Documents").fetchSemanticsNode().boundsInRoot.width
            assertTrue("the rail takes $rail of $root px", rail < root * 0.2f)
            assertTrue("Files' rows are $list of $root px wide", list > root * 0.75f)
            Device.shot("narrow-files")

            compose.goTo("nav:notes")
            compose.until("notes-list")
            assertTrue("Notes shows one pane", !shown("notes-panes"))
            Device.shot("narrow-notes")

            compose.goTo("nav:tasks")
            compose.until("tasks")
            assertTrue("Tasks shows one pane", !shown("tasks-panes"))
            Device.shot("narrow-tasks")

            compose.goTo("nav:library")
            compose.until("library")
            Device.shot("narrow-library")

            compose.goTo("nav:settings")
            compose.until("settings")
            Device.shot("narrow-settings")
        }
    }
}
