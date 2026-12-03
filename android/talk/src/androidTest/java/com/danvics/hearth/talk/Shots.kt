package com.danvics.hearth.talk

import android.content.Intent
import android.graphics.Bitmap
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.ComposeTestRule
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
    fun samples(): ActivityScenario<TalkActivity> {
        val ctx = instrumentation.targetContext
        return ActivityScenario.launch(Intent(ctx, TalkActivity::class.java).putExtra("hearth.talk.samples", true))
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

    /** Whether this run is on a tablet (the list and the chat side by side). */
    val wide: Boolean get() = instrumentation.targetContext.resources.configuration.smallestScreenWidthDp >= 600
}

/** Waits for the node tagged [tag] (up to 20 s). */
@OptIn(ExperimentalTestApi::class)
fun ComposeTestRule.until(tag: String) = waitUntilAtLeastOneExists(hasTestTag(tag), 20_000)
