package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.until
import com.danvics.hearth.Flows.webPage
import kotlinx.coroutines.runBlocking
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not part of the suite: a new Typst document against live Hearth with
 * the lane's temporary account (as LiveFlow, read from
 * /data/local/tmp/hearth-live; HN_ONLY=typst in the live lane). The
 * stand-in draws a placeholder page for /typst/<id>; this proves Hearth's
 * own editor loads in the app's web view: its source editor, then its
 * pages compiled and drawn. The document is removed at the end.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveTypst {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @Test
    fun aNewTypstDocumentOpensInHearthsEditor() {
        val (user, password) = Device.readShell("cat /data/local/tmp/hearth-live").lines()
        Device.launch().use { scenario ->
            compose.until("login")
            compose.onNodeWithTag("login").performScrollTo().performTextInput(user)
            compose.onNodeWithTag("password").performScrollTo().performTextInput(password)
            compose.onNodeWithTag("password").performImeAction()
            compose.files()
            val tag = if (compose.onAllNodes(hasTestTag("new"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "new" else "plus"
            compose.onNodeWithTag(tag, useUnmergedTree = true).performClick()
            compose.until("new-typst")
            compose.onNodeWithTag("new-typst", useUnmergedTree = true).performClick()
            compose.until("typst-template:LETTER")
            compose.onNodeWithTag("typst-template:LETTER").performClick()
            compose.onNodeWithTag("typst-create").performClick()
            val core = Device.services().hearth
            val id = waitFor({ "Letter.typ was not made" }) {
                runBlocking { core.refreshFolder("/") }
                core.fileEntry("/Letter.typ")?.id
            }
            val path = "/typst/$id"
            try {
                compose.webPage("$path?edit=1")
                // Hearth's source editor (CodeMirror, named for readers,
                // inside the open shadow root Editor.tsx gives it).
                waitFor({ "the Typst editor did not load: " + seen(scenario, path) }) {
                    page(scenario, path, EDITOR).takeIf { it == "true" }
                }
                Device.shot("live-typst-editor")
                // On a phone the pages are the Preview tab's: shown, then
                // compiled and the first page drawn for that compile.
                page(scenario, path, "[...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Preview')?.click(); true")
                waitFor({ "the Typst preview did not draw: " + seen(scenario, path) }) {
                    page(scenario, path, DRAWN).takeIf { it == "true" }
                }
                Device.shot("live-typst-preview")
            } finally {
                runBlocking { core.delete("/Letter.typ") }
            }
        }
    }

    /** [script]'s answer from the page at [path]. */
    private fun page(scenario: androidx.test.core.app.ActivityScenario<*>, path: String, script: String) =
        Flows.inPage(scenario, path, script)

    /** Asks [probe] every half second for a minute until it answers;
     *  else a shot of the screen and [failure] (asked then, so it can
     *  say what the page shows). */
    private fun <T : Any> waitFor(failure: () -> String, probe: () -> T?): T {
        val end = System.currentTimeMillis() + 60_000
        while (true) {
            probe()?.let { return it }
            if (System.currentTimeMillis() > end) {
                Device.shot("live-typst-failed")
                error(failure())
            }
            Thread.sleep(500)
        }
    }

    /** What the page at [path] shows: its address, title, the start of
     *  its text and its buttons (to tell a page Hearth answered wrongly
     *  from one the web view never finished). */
    private fun seen(scenario: androidx.test.core.app.ActivityScenario<*>, path: String): String =
        runCatching { page(scenario, path, SEEN) }.getOrElse { "no answer from the page (${it.message})" }

    private companion object {
        /** Whether an element matching a selector is in the page or in
         *  any open shadow root (the editor is mounted in one; Playwright
         *  looks through them on its own, querySelector does not). */
        const val DEEP = "const deep = (sel) => { const look = (root) => root.querySelector(sel) ||" +
            " [...root.querySelectorAll('*')].some(e => e.shadowRoot && look(e.shadowRoot)); return !!look(document) };"

        /** Hearth's Typst source editor is there. */
        const val EDITOR = "(() => { " + DEEP + " return deep('[aria-label=\"Typst source\"]') })()"

        /** What the page shows, for a failure's message. */
        const val SEEN = "(() => { " + DEEP + " return JSON.stringify({ at: location.href, title: document.title," +
            " app: document.documentElement.dataset.app, text: document.body.innerText.slice(0, 400)," +
            " buttons: [...document.querySelectorAll('button')].map(b => b.getAttribute('aria-label') || b.textContent.trim()).slice(0, 20)," +
            " editor: deep('.cm-editor'), pages: document.querySelector('[data-testid=\"typst-pages\"]')?.dataset.pages ?? null }) })()"

        /** The preview has a page, drawn for its newest compile (as
         *  Hearth's own e2e/typst.spec.ts pagesDrawn checks). */
        const val DRAWN = "(() => { const p = document.querySelector('[data-testid=\"typst-pages\"]');" +
            " const first = document.querySelector('.ty-page');" +
            " return !!p && Number(p.dataset.pages) >= 1 && !!first && first.dataset.drawn === p.dataset.version })()"
    }
}
