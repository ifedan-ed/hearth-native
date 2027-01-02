package com.danvics.hearth.talk

import android.content.Intent
import android.graphics.Bitmap
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.talk.app.TalkActivity
import java.io.File
import java.io.FileOutputStream

/**
 * What Talk's instrumented tests share: the runner's arguments (as
 * Hearth's: `hearthOrigin`, the stand-in; `shots`, the screenshots'
 * prefix, device and mode), launching the sample chats, and screenshots
 * of the whole screen into the app's external files (files/shots).
 */
object Shots {
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val args get() = InstrumentationRegistry.getArguments()

    val origin: String get() = args.getString("hearthOrigin") ?: error("run with -e hearthOrigin http://127.0.0.1:18990")
    private val prefix: String get() = args.getString("shots") ?: "shot"

    /** Hearth Talk over the sample chats (no Hearth). */
    fun samples(breakout: Int = 0, answerAfterMs: Long = 0): ActivityScenario<TalkActivity> {
        val ctx = instrumentation.targetContext
        // A call outlives its screen: one an earlier flow failed in is over.
        // Nor does the last one's rest hold up this flow's first call.
        instrumentation.runOnMainSync { com.danvics.hearth.talk.platform.Calls.hangUp(ctx) }
        val until = android.os.SystemClock.uptimeMillis() + 10_000
        while (!com.danvics.hearth.talk.app.OnCall.mayDial.value && android.os.SystemClock.uptimeMillis() < until) Thread.sleep(100)
        return ActivityScenario.launch(
            Intent(ctx, TalkActivity::class.java).putExtra("hearth.talk.samples", true).putExtra("hearth.talk.samples.breakout", breakout)
                .putExtra("hearth.talk.samples.answerAfter", answerAfterMs),
        )
    }

    /** The phone is in its dark look. */
    val isNight: Boolean
        get() = instrumentation.targetContext.getSystemService(android.app.UiModeManager::class.java).nightMode == android.app.UiModeManager.MODE_NIGHT_YES

    /** The phone's dark look on or off, as the person would switch it. */
    fun night(on: Boolean) {
        val fd = instrumentation.uiAutomation.executeShellCommand("cmd uimode night ${if (on) "yes" else "no"}")
        android.os.ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes() }
        instrumentation.waitForIdleSync()
    }

    /** The whole screen, system bars and all, as files/shots/<prefix>-<name>.png. */
    fun shot(name: String) {
        instrumentation.waitForIdleSync()
        Thread.sleep(800)
        val bitmap = instrumentation.uiAutomation.takeScreenshot() ?: error("no screenshot")
        val dir = instrumentation.targetContext.getExternalFilesDir("shots") ?: error("no external files folder")
        FileOutputStream(File(dir, "$prefix-$name.png")).use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    /** Runs [flow] with the app open; a failure keeps the screen as it was
     *  then (fail-[name].png) before it is thrown on. */
    fun <T> guard(name: String, flow: () -> T): T = try {
        flow()
    } catch (e: Throwable) {
        runCatching { shot("fail-$name") }
        throw e
    }

    /**
     * Sends what the chat's field holds and checks it went (the field is
     * empty again, so Send turns back into the microphone). First a real
     * touch on the button; the button's bounds, the keyboard's top and
     * whether that touch sent are written to send-<prefix>.txt beside the
     * shots, so a missed tap can be told from a covered button. If the
     * touch missed, the button's own click action sends.
     */
    @OptIn(ExperimentalTestApi::class)
    fun send(compose: ComposeTestRule) {
        compose.waitForIdle()
        val bounds = compose.onNode(hasTestTag("send")).fetchSemanticsNode().boundsInWindow
        val ime = instrumentation.uiAutomation.windows.firstOrNull { it.type == android.view.accessibility.AccessibilityWindowInfo.TYPE_INPUT_METHOD }
            ?.let { android.graphics.Rect().also(it::getBoundsInScreen) }
        compose.onNode(hasTestTag("send")).performClick()
        val touched = runCatching { compose.waitUntilDoesNotExist(hasTestTag("send"), 3_000) }.isSuccess
        note("send", "send=$bounds keyboard=${ime ?: "none"} touch=${if (touched) "sent" else "missed"}")
        if (!touched) {
            compose.onNode(hasTestTag("send")).performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.OnClick)
            compose.waitUntilDoesNotExist(hasTestTag("send"), 5_000)
        }
    }

    /** Typing can move Send by the full height of the keyboard. Wait for
     *  the button to clear it and settle before a real tap or hold. */
    fun awaitSendAboveKeyboard(compose: ComposeTestRule, scenario: ActivityScenario<TalkActivity>) {
        val ime = WindowInsetsCompat.Type.ime()
        compose.waitUntil(10_000) {
            var top = 0
            scenario.onActivity { activity ->
                val root = activity.window.decorView
                val insets = ViewCompat.getRootWindowInsets(root)
                if (insets != null && insets.isVisible(ime)) top = root.height - insets.getInsets(ime).bottom
            }
            val send = compose.onAllNodes(hasTestTag("send")).fetchSemanticsNodes().singleOrNull()?.boundsInWindow
            send != null && send.width > 0 && send.height > 0 && send.bottom <= top
        }
        compose.untilStill("send", quietMs = 400)
    }

    /** A line in files/shots/<what>-<prefix>.txt (pulled with the shots). */
    fun note(what: String, line: String) {
        val dir = instrumentation.targetContext.getExternalFilesDir("shots") ?: return
        File(dir, "$what-$prefix.txt").appendText(line + "\n")
    }

    /** Talk signed out with the stand-in as its server: the state each
     *  flow that signs in starts from, whatever an earlier one left. */
    fun signedOut() {
        val ctx = instrumentation.targetContext
        com.danvics.hearth.signin.ServerChoice.choose(ctx, origin)
        val core = (ctx.applicationContext as com.danvics.hearth.talk.app.TalkApplication).services(origin)
        kotlinx.coroutines.runBlocking {
            core.hearth.restoreKept()
            core.hearth.signOut()
        }
    }

    /** A POST to the stand-in (its test controls); the answer's body. */
    fun post(path: String, body: String): String {
        val c = java.net.URL("$origin$path").openConnection() as java.net.HttpURLConnection
        c.requestMethod = "POST"
        c.doOutput = true
        c.setRequestProperty("Content-Type", "application/json")
        c.outputStream.use { it.write(body.toByteArray()) }
        val text = (if (c.responseCode < 400) c.inputStream else c.errorStream)?.use { it.readBytes().toString(Charsets.UTF_8) }.orEmpty()
        c.disconnect()
        return text
    }

    /** Whether the system's keyboard is shown (the input method service's own state). */
    fun keyboardShown(): Boolean {
        val fd = instrumentation.uiAutomation.executeShellCommand("dumpsys input_method")
        return android.os.ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes().decodeToString() }.contains("mInputShown=true")
    }

    /**
     * The keyboard put away (a send leaves the field focused and it up),
     * then waited on until it is down and the node tagged [still] has come
     * to rest: a tap made while the keyboard slides moves the screen
     * between the touch's down and up, and lands on what slid under it (a
     * tablet's Calls instead of Settings, a photo scrolled away).
     * One request to hide it was at times ignored on the test machine's emulator
     * (the keyboard still up 10 s later, 2026-12-11; with the focused
     * Compose field it came straight back in five runs of six), so the
     * field's focus is cleared with it, and from the second ask on Back is
     * sent too (the input method takes it first: sent only while the
     * keyboard is up, it never leaves the chat), every half second until
     * the input method says it is down.
     */
    fun keyboardDown(compose: ComposeTestRule, scenario: ActivityScenario<TalkActivity>, still: String) {
        var asked = 0L
        var asks = 0
        compose.waitUntil(10_000) {
            val shown = keyboardShown()
            val now = android.os.SystemClock.uptimeMillis()
            if (shown && now - asked >= 500) {
                asked = now
                asks++
                scenario.onActivity { a ->
                    a.currentFocus?.clearFocus()
                    androidx.core.view.WindowCompat.getInsetsController(a.window, a.window.decorView).hide(androidx.core.view.WindowInsetsCompat.Type.ime())
                }
                if (asks > 1 && keyboardShown()) instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
            }
            !shown
        }
        compose.untilStill(still, quietMs = 400)
    }

    /** Whether this run is on a tablet (the list and the chat side by side). */
    val wide: Boolean get() = instrumentation.targetContext.resources.configuration.smallestScreenWidthDp >= 600
}

/** Waits for the node tagged [tag] (up to 20 s). */
@OptIn(ExperimentalTestApi::class)
fun ComposeTestRule.until(tag: String) = waitUntilAtLeastOneExists(hasTestTag(tag), 20_000)

/** As [until], just after another app's screen was over Talk's: until Talk
 *  is in front again there is no composition to ask, which throws. Asked
 *  through to the end, since that screen (Android's question about a
 *  permission refused for good comes and goes by itself) may come only
 *  after the first look. */
fun ComposeTestRule.untilBack(tag: String) {
    val end = android.os.SystemClock.uptimeMillis() + 30_000
    fun there() = runCatching { onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }.getOrDefault(false)
    while (!there()) {
        if (android.os.SystemClock.uptimeMillis() > end) return until(tag)
        Thread.sleep(100)
    }
}

/**
 * Waits (up to 5 s) until the node tagged [tag] is on screen and still:
 * its bounds unchanged over every read (a frame or so apart) for [quietMs],
 * long enough that two reads cannot both fall inside one frame of a
 * running animation. A list that is still settling (the keyboard going
 * down resizes it) would otherwise move the node, or take it out of the
 * tree, between finding it and tapping it.
 */
fun ComposeTestRule.untilStill(tag: String, quietMs: Long = 100) {
    var last: androidx.compose.ui.geometry.Rect? = null
    var since = 0L
    val still = runCatching {
        waitUntil(5_000) {
            val now = onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().singleOrNull()?.boundsInRoot
            val clock = android.os.SystemClock.uptimeMillis()
            if (now == null || now != last) since = clock
            last = now
            now != null && clock - since >= quietMs
        }
    }
    if (still.isFailure) throw AssertionError("'$tag' did not come to rest within 5 s (last bounds: ${last ?: "not on screen"})")
}
