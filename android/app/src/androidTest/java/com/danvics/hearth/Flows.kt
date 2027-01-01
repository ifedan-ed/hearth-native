package com.danvics.hearth

import com.danvics.hearth.shared.R as SharedR
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.compose.ui.geometry.Offset

/** Steps the flows share. */
@OptIn(ExperimentalTestApi::class)
object Flows {
    const val WAIT = 20_000L

    /** Types [login] and [password] and signs in. */
    fun ComposeTestRule.password(login: String, password: String) {
        until("login")
        onNodeWithTag("login").performScrollTo().performTextInput(login)
        // Sent from the keyboard (its Go key), as people do: a tap on the
        // button could land while the keyboard is still moving the layout.
        onNodeWithTag("password").performScrollTo().performTextInput(password)
        onNodeWithTag("password").performImeAction()
    }

    /** Signed in, the app opens on Home: goes to Files (the phones' pill
     *  or the tablets' sidebar; both tag it nav:files). */
    fun ComposeTestRule.files() {
        // The pill hides while a keyboard is up (one left open by the
        // lane's typed sign-in stayed over the next test's shell): closed
        // first, then the pill is waited for.
        try {
            waitUntil(WAIT) {
                if (onAllNodes(hasTestTag("nav:files")).fetchSemanticsNodes().size == 1) return@waitUntil true
                if (keyboardShown()) shell("input keyevent 4")
                false
            }
        } catch (e: ComposeTimeoutException) {
            Device.shot("failed-nav-files")
            throw e
        }
        // A tap while the shell is still coming in after the sign-in can be
        // lost: tapped again until Files' places show. The pill hides while
        // a keyboard is up, and the emulator's keyboard, once opened by the
        // lane's typed sign-in (adb input), stayed up over the next test's
        // shell (startup-prepare-again failed on that): it is closed (Back
        // closes only the keyboard while it is shown), and each tap is made
        // only while the pill is there.
        try {
            waitUntil(WAIT) {
                if (onAllNodes(hasTestTag("places")).fetchSemanticsNodes().isNotEmpty()) return@waitUntil true
                if (onAllNodes(hasTestTag("nav:files")).fetchSemanticsNodes().size == 1) {
                    // The pill can go between the look and the tap (a
                    // keyboard coming up): the loop looks again.
                    runCatching { onNodeWithTag("nav:files").performClick() }
                } else if (keyboardShown()) {
                    shell("input keyevent 4")
                }
                waitForIdle()
                onAllNodes(hasTestTag("places")).fetchSemanticsNodes().isNotEmpty()
            }
        } catch (e: ComposeTimeoutException) {
            Device.shot("failed-files")
            throw e
        }
    }

    /** Waits for the place tagged [tag] in the navigation (phones' bar or
     *  tablets' sidebar), closing a keyboard left open by the sign-in that
     *  would hide the phones' bar, and taps it. */
    fun ComposeTestRule.goTo(tag: String) {
        try {
            waitUntil(WAIT) {
                if (onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().size == 1) return@waitUntil true
                if (keyboardShown()) shell("input keyevent 4")
                false
            }
        } catch (e: ComposeTimeoutException) {
            Device.shot("failed-" + tag.replace(':', '-'))
            throw e
        }
        onNodeWithTag(tag).performClick()
    }

    /** Notes' every-note list: phones open Notes on the folders (as Apple
     *  Notes does), All Notes is pushed from there; tablets show the list
     *  at once. */
    fun ComposeTestRule.toAllNotes() {
        goTo("nav:notes")
        waitUntil(WAIT) {
            onAllNodes(hasTestTag("notes-list")).fetchSemanticsNodes().isNotEmpty() ||
                onAllNodes(hasTestTag("folder:all")).fetchSemanticsNodes().isNotEmpty()
        }
        if (onAllNodes(hasTestTag("notes-list")).fetchSemanticsNodes().isEmpty()) onNodeWithTag("folder:all").performClick()
        waitUntil(WAIT) { onAllNodes(hasTestTag("notes-list")).fetchSemanticsNodes().isNotEmpty() }
    }

    /** Whether the system's keyboard is shown (the input method service's own state). */
    private fun keyboardShown(): Boolean = shell("dumpsys input_method").contains("mInputShown=true")

    /** A shell command through the instrumentation; its output. */
    private fun shell(command: String): String {
        val fd = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommand(command)
        return android.os.ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes().decodeToString() }
    }

    /** Waits up to [wait] ms for the row named [name] of the list shown
     *  (longer for one an upload makes), scrolling the list to it (at the largest text a folder's last rows are below the
     *  screen, and a lazy list has not made them). */
    /** Brings a phone's New button back after a swipe hid it (it hides
     *  while the content scrolls on, and returns as it scrolls back): a
     *  short swipe down on the list. Nothing on a tablet (Files' own New
     *  stays). */
    fun ComposeTestRule.revealNew() {
        val present = { tag: String -> onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        if (present("plus") || present("new")) return
        val list = listOf("folder-list", "list", "home").firstOrNull(present) ?: return
        onNode(hasTestTag(list)).performTouchInput { swipe(Offset(centerX, top + 200f), Offset(centerX, top + 500f), 300L) }
        waitForIdle()
    }

    fun ComposeTestRule.row(name: String, wait: Long = WAIT) {
        val tag = "row:$name"
        // Most rows are on screen as soon as the list is: scrolling is only
        // tried once the list has had a few seconds to draw them (a scroll
        // through a list still loading could leave it far from its top).
        val scrollFrom = System.currentTimeMillis() + 4_000
        try {
            waitUntil(wait) {
                if (onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().size == 1) return@waitUntil true
                if (System.currentTimeMillis() < scrollFrom) return@waitUntil false
                for (list in listOf("folder-list", "list", "search-results")) {
                    if (onAllNodes(hasTestTag(list)).fetchSemanticsNodes().size != 1) continue
                    try {
                        onNode(hasTestTag(list)).performScrollToNode(hasTestTag(tag))
                    } catch (e: AssertionError) {
                        // Not in this list (yet).
                    }
                }
                onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().size == 1
            }
        } catch (e: ComposeTimeoutException) {
            Device.shot("failed-" + tag.replace(':', '-'))
            throw e
        }
    }

    /** Waits for the node tagged [tag]; on a timeout the screen is kept
     *  (failed-<tag>.png) before the test fails. */
    fun ComposeTestRule.until(tag: String) {
        try {
            waitUntilExactlyOneExists(hasTestTag(tag), WAIT)
        } catch (e: ComposeTimeoutException) {
            Device.shot("failed-" + tag.replace(':', '-'))
            throw e
        }
    }

    /** Taps the top bar's back arrow, when there is one (a phone's
     *  details page; a tablet shows them beside the list). */
    fun ComposeTestRule.backIfShown() {
        val back = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext.getString(SharedR.string.back)
        if (onAllNodes(hasContentDescription(back)).fetchSemanticsNodes().isNotEmpty()) {
            onNode(hasContentDescription(back)).performClick()
        }
    }

    /** Waits for a mark inside a row (the row merges its children's
     *  semantics, so the mark is found in the unmerged tree). */
    fun ComposeTestRule.mark(tag: String) {
        try {
            waitUntil(WAIT) { onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().size == 1 }
        } catch (e: ComposeTimeoutException) {
            Device.shot("failed-" + tag.replace(':', '-'))
            throw e
        }
    }

    /** Waits for the row named [name] and scrolls it wholly into view, so
     *  a tap on its menu button lands on it (a row half under the list's
     *  edge takes the tap on what covers it). */
    fun ComposeTestRule.shownRow(name: String) {
        row(name)
        waitForIdle()
        onNodeWithTag("row:$name").performScrollTo()
        // A row at the list's very foot may lie under a tablet's New
        // button: the list is drawn up a little (it has room for that).
        for (list in listOf("folder-list", "list")) {
            val lists = onAllNodes(hasTestTag(list)).fetchSemanticsNodes()
            if (lists.size != 1) continue
            val foot = lists[0].boundsInRoot.bottom
            val rowFoot = onNodeWithTag("row:$name").fetchSemanticsNode().boundsInRoot.bottom
            if (rowFoot > foot - 300f) {
                onNode(hasTestTag(list)).performTouchInput { swipe(Offset(centerX, bottom - 20f), Offset(centerX, bottom - 320f), 400L) }
                waitForIdle()
            }
        }
    }

    /** Scrolls to the row named [name] and taps it. */
    fun ComposeTestRule.openRow(name: String) {
        row(name)
        // The list settles after a scroll before the tap, so the tap lands
        // on this row and not on the one that was there a frame before.
        waitForIdle()
        onNodeWithTag("row:$name").performScrollTo().performClick()
    }

    /** Waits for the web screen to show the page at [path] (its frame's
     *  WebPath: path and query, as loaded): each place's own page, never
     *  another's. */
    fun ComposeTestRule.webPage(path: String) {
        try {
            waitUntil(WAIT) {
                onAllNodes(hasTestTag("web-page") and SemanticsMatcher.expectValue(com.danvics.hearth.links.WebPath, path))
                    .fetchSemanticsNodes().size == 1
            }
        } catch (e: ComposeTimeoutException) {
            Device.shot("failed-web-$path".replace('/', '-'))
            throw e
        }
    }

    /** The web frame can name a location before the first frame paints.
     *  Require both the visible view and the path in the stand-in's page. */
    fun ComposeTestRule.webContent(scenario: androidx.test.core.app.ActivityScenario<*>, path: String) {
        webPage(path)
        val page = path.substringBefore('?')
        waitUntil(WAIT) {
            var visible = false
            scenario.onActivity { a ->
                visible = webViews(a.window.decorView).any { v ->
                    v.isShown && v.alpha == 1f && v.width > 0 && v.height > 0 &&
                        android.net.Uri.parse(v.url ?: "").path == page
                }
            }
            visible && inPage(scenario, page,
                "document.readyState === 'complete' && document.querySelector('p > small')?.textContent === location.pathname" +
                    " && document.querySelector('a')?.getBoundingClientRect().height > 0") == "true"
        }
    }

    /** A toolbar title alone does not establish that the stand-in
     *  editor rendered the correct file or received the imported bytes. */
    fun ComposeTestRule.officeContent(
        scenario: androidx.test.core.app.ActivityScenario<*>,
        path: String,
        name: String,
        body: String? = null,
    ) {
        webContent(scenario, path)
        val state = inPage(scenario, path,
            "[document.querySelector('h2')?.textContent, document.getElementById('doc')?.value," +
                " document.getElementById('doc')?.getBoundingClientRect().height > 0," +
                " document.getElementById('save')?.getBoundingClientRect().height > 0]")
        val fields = org.json.JSONArray(state)
        check(fields.getString(0) == name && fields.getBoolean(2) && fields.getBoolean(3)) { "no editor for $name" }
        if (body != null) check(fields.getString(1) == body) { "wrong file contents for $name" }
    }

    /** Runs [script] in the web view showing [path] and returns its
     *  answer as evaluateJavascript gives it (JSON: a string is quoted). */
    fun inPage(scenario: androidx.test.core.app.ActivityScenario<*>, path: String, script: String): String {
        val answer = java.util.concurrent.LinkedBlockingQueue<String>()
        scenario.onActivity { a ->
            val view = webViews(a.window.decorView).first { android.net.Uri.parse(it.url ?: "").path == path }
            view.evaluateJavascript(script) { answer.put(it ?: "") }
        }
        return answer.poll(10, java.util.concurrent.TimeUnit.SECONDS) ?: error("no answer from the page at $path")
    }

    private fun webViews(v: android.view.View): List<android.webkit.WebView> = when (v) {
        is android.webkit.WebView -> listOf(v)
        is android.view.ViewGroup -> (0 until v.childCount).flatMap { webViews(v.getChildAt(it)) }
        else -> emptyList()
    }

    /** Waits for [text] anywhere. */
    fun ComposeTestRule.text(text: String) {
        waitUntilAtLeastOneExists(hasText(text), WAIT)
    }
}
