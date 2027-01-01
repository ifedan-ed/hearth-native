package com.danvics.hearth.shortcuts

import com.danvics.hearth.links.LinkRoute
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The quick actions: each action's route, and the three places that
 *  name the actions (this object, shortcuts.xml, the manifest) agreeing. */
class AppShortcutsTest {
    @Test
    fun eachActionHasItsRoute() {
        assertEquals(LinkRoute.NewNote(quick = false), AppShortcuts.routeOf(AppShortcuts.NEW_NOTE, null))
        assertEquals(LinkRoute.NewNote(quick = true), AppShortcuts.routeOf(AppShortcuts.QUICK_NOTE, null))
        assertEquals(LinkRoute.Scan, AppShortcuts.routeOf(AppShortcuts.SCAN, null))
        assertEquals(LinkRoute.Upload(photos = false), AppShortcuts.routeOf(AppShortcuts.UPLOAD_FILES, null))
        assertEquals(LinkRoute.Upload(photos = true), AppShortcuts.routeOf(AppShortcuts.UPLOAD_PHOTOS, null))
        assertEquals(LinkRoute.Search, AppShortcuts.routeOf(AppShortcuts.SEARCH, null))
        assertEquals(LinkRoute.NewTask, AppShortcuts.routeOf(AppShortcuts.NEW_TASK, null))
        assertEquals(LinkRoute.OpenFile("/Documents/Report.pdf"), AppShortcuts.routeOf(AppShortcuts.OPEN_FILE, "/Documents/Report.pdf"))
    }

    @Test
    fun anythingElseIsNoQuickAction() {
        assertNull(AppShortcuts.routeOf("android.intent.action.MAIN", null))
        assertNull(AppShortcuts.routeOf("android.intent.action.VIEW", "/a.txt"))
        assertNull(AppShortcuts.routeOf(null, null))
        // A file's shortcut without a file, or with no path of the tree.
        assertNull(AppShortcuts.routeOf(AppShortcuts.OPEN_FILE, null))
        assertNull(AppShortcuts.routeOf(AppShortcuts.OPEN_FILE, ""))
        assertNull(AppShortcuts.routeOf(AppShortcuts.OPEN_FILE, "/"))
        assertNull(AppShortcuts.routeOf(AppShortcuts.OPEN_FILE, "a.txt"))
    }

    /** The module's folder (Gradle runs the tests there). */
    private fun source(path: String): String = File("src/main", path).readText()

    private fun actionsIn(text: String): List<String> =
        Regex("""action(?: android:name)?="(com\.danvics\.hearth\.[A-Z_]+)"""").findAll(text).map { it.groupValues[1] }.toList()

    @Test
    fun theLaunchersShortcutsFireTheseActionsAtTheActivity() {
        val xml = source("res/xml/shortcuts.xml")
        // In this order: a long press shows the first three and the
        // newest file.
        assertEquals(
            listOf(
                AppShortcuts.UPLOAD_FILES, AppShortcuts.UPLOAD_PHOTOS, AppShortcuts.SCAN, AppShortcuts.NEW_NOTE,
                AppShortcuts.QUICK_NOTE, AppShortcuts.SEARCH, AppShortcuts.NEW_TASK,
            ),
            actionsIn(xml),
        )
        // Every one of them names the activity, and has a route.
        assertEquals(7, Regex("""android:targetClass="com\.danvics\.hearth\.app\.MainActivity"""").findAll(xml).count())
        assertTrue(actionsIn(xml).all { AppShortcuts.routeOf(it, null) != null })
    }

    @Test
    fun theManifestTakesEveryAction() {
        val manifest = source("AndroidManifest.xml")
        assertEquals(
            setOf(
                AppShortcuts.NEW_NOTE, AppShortcuts.QUICK_NOTE, AppShortcuts.SCAN, AppShortcuts.SEARCH,
                AppShortcuts.OPEN_FILE, AppShortcuts.NEW_TASK, AppShortcuts.UPLOAD_FILES, AppShortcuts.UPLOAD_PHOTOS,
            ),
            actionsIn(manifest).toSet(),
        )
        assertTrue(manifest.contains("""android:name="android.app.shortcuts" android:resource="@xml/shortcuts""""))
    }
}
