package com.danvics.hearth

import android.content.ClipboardManager
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.doubleClick
import androidx.compose.ui.test.pinch
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.text.TextLayoutResult
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.goTo
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.app.Timings
import com.danvics.hearth.copilot.CopilotModel
import com.danvics.hearth.files.TestSeams
import android.graphics.Bitmap
import android.graphics.Color
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The Copilot, native, signed in as demo against the stand-in's chats and
 * its scripted answer: the button on the leading side of Home, Files,
 * Notes and the Library; a question asked, the one live line with its
 * step, the Summary while it works and when done (no failed step), the
 * answer with its source chip and its page's card, the source opening the
 * file in Files, the list of chats, Settings' Show steps. Every screen is
 * kept (phone and tablet, light, dark, large text); the list's and the
 * stream's spans are recorded.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class CopilotFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    @After fun seams() {
        TestSeams.takePhoto = null
    }

    private fun shown(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    @Test
    fun askWatchTheStepsAndReadTheAnswer() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            // The button leads every main place's bar.
            compose.until("copilot")
            Device.shot("copilot-home-button")
            compose.goTo("nav:files")
            compose.until("copilot")
            compose.goTo("nav:notes")
            compose.until("copilot")
            compose.goTo("nav:library")
            compose.until("copilot")
            compose.goTo("nav:home")

            // A question: slow enough to see the line move.
            Device.web("POST", "/standin/copilot", """{"delay_ms":160}""")
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            compose.until("copilot-field")
            Device.shot("copilot-new-chat")
            compose.onNodeWithTag("copilot-field").performTextInput("Make a page from my welcome file")
            send("Make a page from my welcome file")
            compose.until("copilot-working")
            Device.shot("copilot-working")
            // The Summary, live: it moves on while open.
            compose.onNodeWithTag("copilot-working").performClick()
            compose.until("copilot-summary")
            Device.shot("copilot-summary-live")
            compose.onNodeWithTag("copilot-summary-close").performClick()
            compose.waitUntil(WAIT) { !shown("copilot-summary") }

            // Done: the answer replaces the line; Summary among its actions.
            compose.waitUntil(30_000) { shown("copilot-summary-open") }
            check(!shown("copilot-working")) { "the line stayed after the answer" }
            compose.until("copilot-answer")
            Device.shot("copilot-answer")
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-card-page"))
            Device.shot("copilot-page-card")
            // The answer's actions may sit off screen below the card (and
            // the keyboard): brought into view before the tap.
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-summary-open"))
            compose.onNodeWithTag("copilot-summary-open").performClick()
            compose.until("copilot-summary")
            Device.shot("copilot-summary")
            compose.onNodeWithTag("copilot-summary-close").performClick()
            compose.waitUntil(WAIT) { !shown("copilot-summary") }
            Timings.last(CopilotModel.DRAWN_SPAN)?.let { Device.record("copilot-stream-drawn-debug", it) }

            // The list of chats: the new one first among Hearth's.
            // Phones: the bar's Chats button; tablets show it beside the chat.
            val phone = shown("copilot-list")
            if (phone) compose.onNodeWithTag("copilot-list").performClick()
            compose.until("copilot-chats")
            compose.waitForIdle()
            Timings.last(CopilotModel.LIST_SPAN)?.let { Device.record("copilot-list-debug", it) }
            Device.shot("copilot-chats")
            if (phone) Device.readShell("input keyevent 4")

            // A source chip shows its sheet (number, kind, title, place);
            // its Open opens the file in its viewer over Files (another
            // app for a text file), then the app is brought back.
            compose.waitUntil(WAIT) { shown("copilot-source") }
            // The chips follow the answer, below the screen's end.
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-source"))
            compose.onAllNodes(hasTestTag("copilot-source")).onFirst().performClick()
            compose.until("copilot-source-sheet")
            check(shown("copilot-field")) { "the source opened at once" }
            Device.shot("copilot-source-sheet")
            compose.onNodeWithTag("copilot-source-open").performClick()
            copilotLeft()
            Device.backToApp(it)
            compose.waitUntil(WAIT) { !shown("copilot-field") }
            Device.shot("copilot-source-opened")

            // Settings: Show steps.
            compose.goTo("nav:home")
            compose.until("account")
            compose.onNodeWithTag("account").performClick()
            compose.until("settings")
            compose.onNodeWithTag("settings").performScrollToNode(hasTestTag("copilot-steps:hidden"))
            compose.onNodeWithTag("copilot-steps:listed").performClick()
            compose.waitUntil(WAIT) {
                compose.onNodeWithTag("copilot-steps:listed").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Selected) == true
            }
            Device.shot("copilot-settings-show-steps")
        }
    }

    /**
     * A finished answer selected in place, on the stand-in's long answer
     * (core/crates/copilot/tests/fixtures/long-answer.md): a long press
     * selects a word, a press and a drag select from it across lines, and
     * a copy puts exactly that on the clipboard. A link in the
     * answer opens its folder. A longer chat is then scrolled through and
     * back, its janky frames recorded.
     */
    /**
     * Attach's Take photo, the camera stood in (TestSeams.takePhoto writes
     * a JPEG where the camera would): the photo comes in as a picture
     * beside the field, as a picked one does, and the question carries it
     * (its turn shows it).
     */
    @Test
    fun takePhotoAttachesAPicture() {
        TestSeams.takePhoto = { f ->
            val b = Bitmap.createBitmap(640, 480, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(140, 190, 230)) }
            f.outputStream().use { b.compress(Bitmap.CompressFormat.JPEG, 90, it) }
            true
        }
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            compose.until("copilot-field")
            compose.onNodeWithTag("copilot-attach").performClick()
            compose.until("copilot-attach-camera")
            Device.shot("copilot-camera-attach")
            compose.onNodeWithTag("copilot-attach-camera").performClick()
            val chip = SemanticsMatcher("an attached photo") { n ->
                n.config.getOrNull(androidx.compose.ui.semantics.SemanticsProperties.TestTag)?.startsWith("copilot-attached:Photo ") == true
            }
            compose.waitUntil(20_000) { compose.onAllNodes(chip).fetchSemanticsNodes().size == 1 }
            Device.shot("copilot-camera-photo")
            ask("What is in this?")
            // ask() can return before the send has gone through (Stop not
            // shown yet); the chip leaves once the question is sent.
            compose.waitUntil(WAIT) { compose.onAllNodes(chip).fetchSemanticsNodes().isEmpty() }
            compose.until("copilot-attached")
            compose.waitUntil(60_000) { !shown("copilot-stop") && shown("copilot-send") }
            Device.shot("copilot-camera-sent")
        }
    }

    /**
     * A long answer streaming: scrolled up mid-stream, the chat stays where
     * the person put it while words keep coming below, and Jump to latest
     * shows; tapped, the chat goes to the end and follows again.
     */
    @Test
    fun followsOnlyAtTheEnd() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            // A first long answer in full, so the chat is taller than the
            // screen; then a second one, slow.
            Device.web("POST", "/standin/copilot", """{"delay_ms":5}""")
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            ask("Write a long note")
            Device.web("POST", "/standin/copilot", """{"delay_ms":250}""")
            compose.until("copilot-field")
            compose.onNodeWithTag("copilot-field").performTextInput("One more long note")
            send("One more long note")
            compose.until("copilot-stop")
            Thread.sleep(2_000)
            compose.onNodeWithTag("copilot-turns").performTouchInput { swipeDown() }
            compose.waitUntil(15_000) { shown("copilot-jump") }
            // The first turn: its top moves only when the chat scrolls.
            val top = compose.onAllNodes(hasTestTag("copilot-turn")).onFirst().fetchSemanticsNode().boundsInRoot.top
            Thread.sleep(3_000)
            check(shown("copilot-stop")) { "the answer finished before the check" }
            val still = compose.onAllNodes(hasTestTag("copilot-turn")).onFirst().fetchSemanticsNode().boundsInRoot.top
            check(kotlin.math.abs(still - top) < 2f) { "the chat moved while the person read above: $top -> $still" }
            Device.shot("copilot-scrolled-up")
            compose.onNodeWithTag("copilot-jump").performClick()
            compose.waitUntil(WAIT) { !shown("copilot-jump") }
            compose.waitUntil(WAIT) {
                compose.onAllNodes(hasTestTag("copilot-turn")).fetchSemanticsNodes().firstOrNull()?.boundsInRoot?.top?.let { it < top - 50f } ?: true
            }
            Device.shot("copilot-following")
            Device.web("POST", "/standin/copilot", """{"delay_ms":25}""")
        }
    }

    @Test
    fun selectCopyAndOpenALink() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            Device.web("POST", "/standin/copilot", """{"delay_ms":5}""")
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            ask("Write a long note")

            // A long press on the heading's first word: that word.
            val heading = hasText("Harbour Lights")
            compose.onNodeWithTag("copilot-turns").performScrollToNode(heading)
            Device.shot("copilot-select-answer")
            val first = layoutOf(heading).getBoundingBox(1).center
            val word = copy("copilot-select-word") { compose.onNode(heading).performTouchInput { longClick(first) } }
            check(word == "Harbour") { "the long press copied \"$word\"" }

            // A press and a drag: from the paragraph's first word to the
            // first word of its second line.
            val para = hasText("Harbour Lights is a story", substring = true)
            compose.onNodeWithTag("copilot-turns").performScrollToNode(para)
            val layout = layoutOf(para)
            check(layout.lineCount >= 2) { "the paragraph is on one line" }
            val words = layout.layoutInput.text.text
            val from = layout.getBoundingBox(1).center
            val to = layout.getBoundingBox(layout.getLineStart(1) + 1).center
            val dragged = copy("copilot-select-drag") {
                compose.onNode(para).performTouchInput {
                    down(from)
                    advanceEventTime(viewConfiguration.longPressTimeoutMillis + 300)
                    for (i in 1..10) moveTo(from + (to - from) * (i / 10f))
                    up()
                }
            }
            check(dragged.length > layout.getLineStart(1) && words.startsWith(dragged)) {
                "the drag copied \"$dragged\", not the paragraph's start to its second line"
            }

            // A link opens its folder in Files.
            val link = hasText("Documents folder", substring = true)
            compose.onNodeWithTag("copilot-turns").performScrollToNode(link)
            val item = layoutOf(link)
            val at = item.layoutInput.text.text.indexOf("Documents folder")
            val target = item.getBoundingBox(at + 3).center
            compose.onNode(link).performTouchInput { click(target) }
            compose.waitUntil(WAIT) { !shown("copilot-field") }
            compose.row("Contract.pdf")
            Device.shot("copilot-select-link-opened")

            // A longer chat: two more answers, then scrolled through and back
            // (the Copilot's button leads Files' top, not the folder).
            repeat(3) { if (!shown("copilot")) { Device.readShell("input keyevent KEYCODE_BACK"); compose.waitForIdle() } }
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            ask("Write a long note again")
            ask("One more long note")
            val app = instrumentation.targetContext.packageName
            Device.readShell("dumpsys gfxinfo $app reset")
            repeat(3) {
                compose.onNodeWithTag("copilot-turns").performTouchInput { swipeDown(durationMillis = 250) }
                compose.onNodeWithTag("copilot-turns").performTouchInput { swipeUp(durationMillis = 250) }
            }
            compose.waitForIdle()
            val janky = Regex("""Janky frames: \d+ \(([\d.]+)%\)""").find(Device.readShell("dumpsys gfxinfo $app"))
            janky?.let { Device.record("copilot-scroll-janky-percent-debug", it.groupValues[1].toDouble()) }
            Device.shot("copilot-select-scrolled")
            Device.web("POST", "/standin/copilot", """{"delay_ms":25}""")
        }
    }

    /**
     * What the web's Copilot does besides asking, on the stand-in's chats
     * (kept as a tree of versions, as Hearth keeps them): a question
     * edited, its versions' arrows; an answer given again, its answers'
     * arrows; Branch from here and its chip; an answer saved as PDF (the
     * snackbar's Show); a presentation's slides and a figure; a proposal
     * confirmed; the history's folder, move, pin, search and archive.
     * Every step is kept as a screenshot.
     */
    @Test
    fun editBranchCardsAndHistory() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            ask("One")
            ask("Two")
            // Edit the second question: a version beside it, with arrows.
            compose.onAllNodes(hasTestTag("copilot-edit")).onLast().press()
            compose.until("copilot-edit-field")
            compose.onNodeWithTag("copilot-edit-field").performTextReplacement("Two, again")
            compose.waitUntil(WAIT) { compose.onAllNodes(hasText("Two, again", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            Device.shot("copilot-parity-editing")
            // Send lies under the field, below the keyboard: the keyboard
            // goes, and the chat brings it into view.
            Device.readShell("input keyevent 4")
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-edit-send"))
            compose.onNodeWithTag("copilot-edit-send").press()
            compose.waitUntil(60_000) { shown("copilot-version") && !shown("copilot-stop") }
            Device.shot("copilot-parity-versions")
            compose.onNodeWithTag("copilot-version-previous").press()
            compose.waitUntil(WAIT) { compose.onAllNodes(hasText("Two")).fetchSemanticsNodes().isNotEmpty() }
            Device.shot("copilot-parity-version-back")

            // Answer the last question again: two answers, with arrows.
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-again"))
            compose.onAllNodes(hasTestTag("copilot-again")).onLast().press()
            compose.waitUntil(60_000) { shown("copilot-answers") && !shown("copilot-stop") }
            Device.shot("copilot-parity-answers")

            // Branch from the first answer: its chip over the field.
            // The first turn (item 1, after the older turns' row): at the
            // largest text the list holds only the turns near the screen.
            compose.onNodeWithTag("copilot-turns").performScrollToIndex(1)
            compose.onAllNodes(hasTestTag("copilot-more")).onFirst().press()
            compose.until("copilot-branch")
            Device.shot("copilot-parity-more")
            compose.onNodeWithTag("copilot-branch").performClick()
            compose.until("copilot-branching")
            Device.shot("copilot-parity-branching")
            ask("Other")
            check(!shown("copilot-branching")) { "the branch chip stayed after the question" }

            // Saved as a PDF: the snackbar says where, with Show.
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-more"))
            compose.onAllNodes(hasTestTag("copilot-more")).onLast().press()
            compose.until("copilot-save-as")
            compose.onNodeWithTag("copilot-save-as").performClick()
            compose.until("copilot-save:pdf")
            compose.onNodeWithTag("copilot-save:pdf").performClick()
            compose.waitUntil(WAIT) { compose.onAllNodes(hasText("Saved Answer.pdf")).fetchSemanticsNodes().isNotEmpty() }
            Device.shot("copilot-parity-saved")
            // The snackbar lies over the field's row on a phone: gone
            // (its short time) before the next question is typed and sent.
            compose.waitUntil(WAIT) { compose.onAllNodes(hasText("Saved Answer.pdf")).fetchSemanticsNodes().isEmpty() }

            // A presentation and a figure: the slides and the picture.
            ask("Make a presentation with a chart")
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-slide"))
            compose.waitUntil(WAIT) { shown("copilot-save-to-files") }
            Device.shot("copilot-parity-slides")
            compose.onNodeWithTag("copilot-slide-next").press()
            compose.waitUntil(WAIT) { compose.onAllNodes(hasText("2 / 3")).fetchSemanticsNodes().isNotEmpty() }
            Device.shot("copilot-parity-slide-2")
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-picture"))
            Device.shot("copilot-parity-figure")

            // A proposal: confirmed, the turn goes on to its words.
            ask("Mail Sam the plan")
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-confirm"))
            Device.shot("copilot-parity-proposal")
            compose.onNodeWithTag("copilot-confirm").performClick()
            compose.waitUntil(60_000) { compose.onAllNodes(hasText("The mail to Sam is sent.", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            Device.shot("copilot-parity-confirmed")

            // The history: a folder, the chat moved into it and pinned,
            // found by its words, then archived.
            val phone = shown("copilot-list")
            if (phone) compose.onNodeWithTag("copilot-list").performClick()
            compose.until("copilot-chats")
            compose.onNodeWithTag("copilot-folder-new").performClick()
            compose.until("copilot-name")
            compose.onNodeWithTag("copilot-name").performTextInput("Garden")
            compose.onNodeWithTag("copilot-name-save").performClick()
            compose.until("copilot-folder:Garden")
            // Rename: the old name comes selected, so typing replaces it (the
            // words went in before it), and back.
            compose.onNodeWithTag("copilot-chat-menu:One").performClick()
            compose.until("copilot-chat-rename")
            compose.onNodeWithTag("copilot-chat-rename").performClick()
            compose.until("copilot-name")
            compose.onNodeWithTag("copilot-name").performTextInput("Uno")
            compose.onNodeWithTag("copilot-name-save").performClick()
            compose.until("copilot-chat:Uno")
            compose.onNodeWithTag("copilot-chat-menu:Uno").performClick()
            compose.until("copilot-chat-rename")
            compose.onNodeWithTag("copilot-chat-rename").performClick()
            compose.until("copilot-name")
            compose.onNodeWithTag("copilot-name").performTextInput("One")
            compose.onNodeWithTag("copilot-name-save").performClick()
            compose.until("copilot-chat:One")
            compose.onNodeWithTag("copilot-chat-menu:One").performClick()
            compose.until("copilot-chat-move")
            Device.shot("copilot-parity-chat-menu")
            compose.onNodeWithTag("copilot-chat-move").performClick()
            compose.until("copilot-move-to:Garden")
            compose.onNodeWithTag("copilot-move-to:Garden").performClick()
            compose.onNodeWithTag("copilot-folder:Garden").performClick()
            compose.until("copilot-chat:One")
            Device.shot("copilot-parity-folder")
            compose.onNodeWithTag("copilot-search").performTextInput("mail")
            compose.waitUntil(WAIT) { compose.onAllNodes(hasText("Found")).fetchSemanticsNodes().isNotEmpty() }
            Device.shot("copilot-parity-search")
            compose.onNodeWithTag("copilot-search").performTextClearance()
            // Archived, then deleted from the Archive: it leaves that list
            // at once (the list once kept it until it was opened again).
            compose.until("copilot-chat-menu:One")
            compose.onNodeWithTag("copilot-chat-menu:One").performClick()
            compose.until("copilot-chat-archive")
            compose.onNodeWithTag("copilot-chat-archive").performClick()
            compose.waitUntil(WAIT) { !shown("copilot-chat:One") }
            compose.until("copilot-archive")
            compose.onNodeWithTag("copilot-chats").performScrollToNode(hasTestTag("copilot-archive"))
            compose.onNodeWithTag("copilot-archive").performClick()
            compose.until("copilot-chat:One")
            Device.shot("copilot-parity-archive")
            compose.onNodeWithTag("copilot-chat-menu:One").performClick()
            compose.until("copilot-chat-delete")
            compose.onNodeWithTag("copilot-chat-delete").performClick()
            compose.waitUntil(WAIT) { !shown("copilot-chat:One") }
            compose.waitUntil(WAIT) { compose.onAllNodes(hasText("Nothing archived")).fetchSemanticsNodes().isNotEmpty() }
            // The system's Back leaves the Archive for the chats.
            Device.readShell("input keyevent KEYCODE_BACK")
            compose.waitUntil(WAIT) { compose.onAllNodes(hasText("Nothing archived")).fetchSemanticsNodes().isEmpty() }
            compose.until("copilot-chats")
        }
    }

    /**
     * An SVG the Copilot writes as a file: its card shows the drawing,
     * never its code, a tap shows it larger; confirmed, Open opens the
     * file over its folder in Files, never the file as a folder ("That is
     * not a folder", build 24), in the app's own picture viewer (Android's
     * photo viewer drew a broken picture, build 25): zoomed by a double
     * tap, Share and Download there. From its row in Files it opens there
     * too.
     */
    @Test
    fun aDrawingShownAndOpenOpensTheFile() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            ask("Draw an svg of the plan")
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-drawing"))
            check(compose.onAllNodes(hasText("<svg", substring = true)).fetchSemanticsNodes().isEmpty()) { "the drawing's code is on the card" }
            Device.shot("copilot-drawing-card")
            compose.onNodeWithTag("copilot-drawing").press()
            compose.until("copilot-drawing-full")
            Device.shot("copilot-drawing-larger")
            Device.readShell("input keyevent KEYCODE_BACK")
            compose.waitUntil(WAIT) { !shown("copilot-drawing-full") }

            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-confirm"))
            compose.onNodeWithTag("copilot-confirm").performClick()
            compose.waitUntil(60_000) { compose.onAllNodes(hasText("Sketch.svg is saved", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-proposal-open"))
            Device.shot("copilot-drawing-done")
            compose.onNodeWithTag("copilot-proposal-open").press()
            copilotLeft()
            // The drawing in the app's own viewer, never another app's.
            compose.until("svg-viewer-picture")
            compose.until("svg-viewer-share")
            compose.until("svg-viewer-download")
            Thread.sleep(1_500)
            val whole = colourOnScreen()
            check(whole > 0.02) { "the viewer drew no picture ($whole of the screen in colour)" }
            Device.shot("copilot-drawing-viewer")
            // A double tap on the drawing (its top part: the picture is as
            // wide as the screen) zooms into it: more of the screen in its
            // colour; another shows it whole again.
            val onIt: androidx.compose.ui.test.TouchInjectionScope.() -> Offset = { Offset(centerX, top + width * 0.3f) }
            compose.onNodeWithTag("svg-viewer-picture").performTouchInput { doubleClick(onIt()) }
            Thread.sleep(1_500)
            val zoomed = colourOnScreen()
            check(zoomed > whole * 1.5) { "a double tap did not zoom in ($whole -> $zoomed)" }
            Device.shot("copilot-drawing-viewer-zoomed")
            compose.onNodeWithTag("svg-viewer-picture").performTouchInput { doubleClick(onIt()) }
            Thread.sleep(1_500)
            check(colourOnScreen() < zoomed) { "a second double tap did not zoom out" }
            Device.shot("copilot-drawing-viewer-whole")
            compose.onNodeWithTag("svg-viewer-picture").performTouchInput {
                val at = onIt()
                pinch(at - Offset(40f, 0f), at - Offset(300f, 0f), at + Offset(40f, 0f), at + Offset(300f, 0f))
            }
            Thread.sleep(1_500)
            check(colourOnScreen() > whole * 1.5) { "a pinch did not zoom in" }
            Device.shot("copilot-drawing-viewer-pinched")
            compose.onNodeWithTag("svg-viewer-close").performClick()
            compose.waitUntil(WAIT) { !shown("svg-viewer") }
            // Behind it, Files at its folder.
            compose.row("Sketch.svg")
            check(compose.onAllNodes(hasText("That is not a folder")).fetchSemanticsNodes().isEmpty()) { "Open treated the file as a folder" }
            Device.shot("copilot-drawing-its-folder")
            // From its row: the same viewer; Back closes it.
            compose.onNodeWithTag("row:Sketch.svg").performClick()
            compose.until("svg-viewer-picture")
            Thread.sleep(1_500)
            check(colourOnScreen() > 0.02) { "the viewer drew no picture from Files" }
            Device.shot("files-svg-viewer")
            Device.readShell("input keyevent KEYCODE_BACK")
            compose.waitUntil(WAIT) { !shown("svg-viewer") }
            compose.row("Sketch.svg")
        }
    }

    /** How much of the screen is in colour (saturated, as a drawing's
     *  fills; the app's bars and text are greys): 0 to 1, from a
     *  screenshot sampled every fourth pixel. */
    private fun colourOnScreen(): Double {
        val shot = checkNotNull(androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()) { "no screenshot" }
        var coloured = 0
        var all = 0
        for (y in 0 until shot.height step 4) for (x in 0 until shot.width step 4) {
            val c = shot.getPixel(x, y)
            val r = (c shr 16) and 0xff
            val g = (c shr 8) and 0xff
            val b = c and 0xff
            if (maxOf(r, g, b) - minOf(r, g, b) > 60) coloured++
            all++
        }
        return coloured.toDouble() / all
    }

    /** Waits until the Copilot has closed over Files: its field gone, or
     *  the whole app behind the viewer a file opened in (no hierarchy to
     *  look at then). */
    private fun copilotLeft() = compose.waitUntil(WAIT) { runCatching { !shown("copilot-field") }.getOrDefault(true) }

    /** A tap by the node's own click action: a control below the screen's
     *  edge (under the field or the keyboard) is pressed all the same, as
     *  a touch at its place would miss it. */
    private fun SemanticsNodeInteraction.press() = performSemanticsAction(SemanticsActions.OnClick)

    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private var lastCopied = ""

    /** Asks [question] in the chat open and waits for the answer to end. */
    private fun ask(question: String) {
        compose.until("copilot-field")
        compose.onNodeWithTag("copilot-field").performTextInput(question)
        send(question)
        compose.waitUntil(60_000) { !shown("copilot-stop") && shown("copilot-send") }
    }

    /**
     * Sends the words typed in the field ([question], for the failure's
     * words) and checks they went: the field empties as they are sent.
     * Send turns on with the words (a slow first frame can lag the typing,
     * and a tap on it still off does nothing) and is waited on until it
     * stands still: the keyboard coming up with the typing moves the
     * field's row, and a tap made while it slides misses the button (a
     * tablet, the test machine, 2026-12-11). Should the touch still miss (a
     * snackbar over the row), the button's own click action sends.
     */
    private fun send(question: String) {
        compose.waitUntil(WAIT) {
            compose.onNodeWithTag("copilot-send").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Disabled) == null
        }
        var last: androidx.compose.ui.geometry.Rect? = null
        var since = 0L
        compose.waitUntil(WAIT) {
            val now = compose.onNodeWithTag("copilot-send").fetchSemanticsNode().boundsInRoot
            val clock = android.os.SystemClock.uptimeMillis()
            if (now != last) since = clock
            last = now
            clock - since >= 400
        }
        val empty = {
            compose.onNodeWithTag("copilot-field").fetchSemanticsNode().config.getOrNull(SemanticsProperties.EditableText)?.text.isNullOrEmpty()
        }
        compose.onNodeWithTag("copilot-send").performClick()
        val touched = runCatching { compose.waitUntil(3_000) { empty() } }.isSuccess
        if (!touched) {
            compose.onNodeWithTag("copilot-send").performSemanticsAction(SemanticsActions.OnClick)
            try {
                compose.waitUntil(WAIT) { empty() }
            } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
                Device.shot("failed-copilot-ask")
                throw AssertionError("'$question' was not sent", e)
            }
        }
    }

    /** The text's layout as drawn, for the places of its characters. */
    private fun layoutOf(matcher: SemanticsMatcher): TextLayoutResult {
        val out = mutableListOf<TextLayoutResult>()
        compose.onNode(matcher).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(out)
        return out.single()
    }

    /** Makes a selection with [select] (its screen kept as [shot]),
     *  copies it with the copy key (KEYCODE_COPY, which the selection
     *  handles itself), and answers what the clipboard then holds (which
     *  differs from what the last copy put there). The system's floating
     *  menu is not used: under the test rule's touches it came up in two
     *  of about fourteen tries, and UI Automator could not wait for it. */
    private fun copy(shot: String, select: () -> Unit): String {
        val clipboard = instrumentation.targetContext.getSystemService(ClipboardManager::class.java)
        fun clip(): String {
            var text = ""
            instrumentation.runOnMainSync { text = clipboard.primaryClip?.getItemAt(0)?.text?.toString().orEmpty() }
            return text
        }
        select()
        Device.shot(shot)
        Device.readShell("input keyevent KEYCODE_COPY")
        var text = ""
        compose.waitUntil(WAIT) {
            text = clip()
            text.isNotEmpty() && text != lastCopied
        }
        lastCopied = text
        return text
    }
}
