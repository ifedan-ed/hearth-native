package com.danvics.hearth

import android.content.Intent
import android.net.Uri
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.backIfShown
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.files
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
            // Signed in, the app opens on Home: the round actions, the recent files.
            compose.until("home")
            Device.shot("home")
            compose.files()
            compose.row("Documents")
            compose.row("Welcome.txt")
            Device.shot("files")

            // /Big from Hearth, then again from the cache. Both are recorded;
            // the budget (plan 5.4: first rows in 50 ms) is judged by the
            // emulator lane on the benchmark build, since a debuggable
            // build's Compose runs several times slower than an installed
            // app's.
            compose.openRow("Big")
            compose.row("folder 00000")
            Device.shot("big")
            Timings.last(FilesModel.firstRowsSpan("/Big"))?.let { Device.record("big-first-open-debug", it) }
            compose.backIfShown()
            compose.row("Documents")
            compose.openRow("Big")
            compose.row("folder 00000")
            val cached = Timings.last(FilesModel.firstRowsSpan("/Big")) ?: error("no first-rows span")
            Device.record("big-first-rows-cached-debug", cached)
            compose.backIfShown()

            compose.openRow("Welcome.txt")
            compose.waitUntilExactlyOneExists(hasTestTag("details"), WAIT)
            Device.shot("details")
            compose.backIfShown()

            // Mail, a main place not native yet: its web screen in the
            // app's frame, through a ticket.
            compose.until("nav:mail")
            compose.onNodeWithTag("nav:mail").performClick()
            compose.until("web-page")
            Device.shot("mail-web")
            // The other apps: More's list on phones, the sidebar on tablets;
            // one of them opens as a screen with its own bar.
            if (compose.onAllNodes(hasTestTag("nav:more")).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("nav:more").performClick()
                compose.until("more")
                Device.shot("more")
                compose.onNodeWithTag("app:calendar").performClick()
                compose.until("web-page")
                Device.shot("calendar-web")
                compose.backIfShown()
                compose.until("more")
            } else {
                compose.onNodeWithTag("nav:calendar").performClick()
                compose.until("web-page")
                Device.shot("calendar-web")
            }
            // The New button's sheet (phones), from Home.
            compose.onNodeWithTag("nav:home").performClick()
            compose.until("home")
            if (compose.onAllNodes(hasTestTag("plus")).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("plus").performClick()
                compose.until("new-sheet")
                Device.shot("new-sheet")
                InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
                compose.until("home")
            }
            compose.files()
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
