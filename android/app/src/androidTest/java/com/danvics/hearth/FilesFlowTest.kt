package com.danvics.hearth

import android.content.Intent
import android.net.Uri
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.backIfShown
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.app.Timings
import com.danvics.hearth.files.FilesModel
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Signed in as demo: Files, the 10,000-row folder, a file, Apps, Settings, sign-out. */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class FilesFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @Test
    fun demoBrowsesAndSignsOut() {
        Device.launch().use { scenario ->
            compose.until("login")
            Device.shot("signin")
            compose.password("demo", "demo")
            compose.row("Documents")
            compose.row("Welcome.txt")
            Device.shot("files")

            // /Big from Hearth, then again from the cache. Both are recorded;
            // the budget (plan 5.4: first rows in 50 ms) is judged by the
            // emulator lane on the benchmark build, since a debuggable
            // build's Compose runs several times slower than an installed
            // app's.
            compose.onNodeWithTag("row:Big").performClick()
            compose.row("folder 00000")
            Device.shot("big")
            Timings.last(FilesModel.firstRowsSpan("/Big"))?.let { Device.record("big-first-open-debug", it) }
            compose.backIfShown()
            compose.row("Documents")
            compose.onNodeWithTag("row:Big").performClick()
            compose.row("folder 00000")
            val cached = Timings.last(FilesModel.firstRowsSpan("/Big")) ?: error("no first-rows span")
            Device.record("big-first-rows-cached-debug", cached)
            compose.backIfShown()

            compose.onNodeWithTag("row:Welcome.txt").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("details"), WAIT)
            Device.shot("details")
            compose.backIfShown()

            compose.onNodeWithTag("nav:apps").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("app:mail"), WAIT)
            Device.shot("apps")
            // An app not native yet: its web screen, through a ticket.
            compose.onNodeWithTag("app:mail").performClick()
            compose.until("web-page")
            Device.shot("apps-web")
            compose.onNodeWithContentDescription(InstrumentationRegistry.getInstrumentation().targetContext.getString(R.string.close)).performClick()
            compose.until("app:files")
            compose.onNodeWithTag("app:files").performClick()
            compose.row("Documents")

            compose.onNodeWithTag("account").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("settings"), WAIT)
            Device.shot("settings")
            connect(scenario)

            compose.onNodeWithTag("sign-out").performScrollTo().performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("sign-out-confirm"), WAIT)
            Device.shot("sign-out")
            compose.onNodeWithTag("sign-out-confirm").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("login"), WAIT)
            Device.screencap("demo")
        }
    }

    /** Connect this device: Hearth's page opens in a browser tab, the
     *  stand-in approves at its second poll, and Settings shows it. */
    private fun connect(scenario: ActivityScenario<MainActivity>) {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val browser = ctx.packageManager.resolveActivity(Intent(Intent.ACTION_VIEW, Uri.parse("http://example.org")), 0) != null
        compose.onNodeWithTag("connect").performClick()
        if (browser) {
            // Back from the browser tab to the app (it polls meanwhile).
            Device.backToApp(scenario)
            compose.waitUntilExactlyOneExists(hasTestTag("sync-connected"), WAIT)
        } else {
            compose.waitUntilExactlyOneExists(hasText(ctx.getString(R.string.no_browser)), WAIT)
        }
        Device.shot("settings-connected")
    }
}
