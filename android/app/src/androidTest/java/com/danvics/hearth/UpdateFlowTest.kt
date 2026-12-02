package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The in-app updater as the person meets it: the stand-in offers a newer
 * build signed with its test key (the lane serves the app's own debug APK
 * as that build), Settings shows "Update available", Update downloads and
 * checks it, and the system's own installer comes up to confirm; it is
 * cancelled there and the update is offered again. A refused offer (here
 * another key's signature) shows nothing. Screenshots of each.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class UpdateFlowTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val pkg = InstrumentationRegistry.getInstrumentation().targetContext.packageName

    @Before fun clean() {
        Device.resetStandin()
        Device.signedOut()
        // This app may install packages, as the person allows it once in
        // the system's screen; the installer then shows its confirmation.
        Device.readShell("appops set $pkg REQUEST_INSTALL_PACKAGES allow")
    }

    /** Nothing offered after this class (a reset leaves the offer). */
    @After fun standin() = Device.offerRelease("none", 0)

    // Quarantined (docs/todo.md): the system's installer screen is not always
    // closed on GitHub's phone emulator, and stays over every later step of
    // the lane (the mailed link, /Big, the Files app's checks all failed).
    @org.junit.Ignore("quarantined: the installer screen stays open on the phone emulator")
    @Test
    fun offeredCheckedConfirmedBySystem() {
        Device.offerRelease("good", 100_000)
        Device.launch(releaseKey = Device.releaseKey()).use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("account")
            compose.onNodeWithTag("account").performClick()
            compose.until("settings")
            compose.until("update")
            compose.onNodeWithTag("update").performScrollTo()
            Device.shot("update-available")

            compose.onNodeWithTag("update-install").performClick()
            assertTrue("the system's installer shows", installerInFront())
            Device.shot("update-confirm")
            // Cancelled in the system's screen: offered again.
            cancelInstaller()
            compose.waitUntilExactlyOneExists(hasTestTag("update-install"), WAIT)
            Device.screencap("update")
        }
    }

    @Test
    fun anotherKeysBuildIsNotOffered() {
        Device.offerRelease("bad-signature", 100_000)
        Device.launch(releaseKey = Device.releaseKey()).use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("account")
            compose.onNodeWithTag("account").performClick()
            compose.until("settings")
            compose.until("sign-out")
            compose.waitForIdle()
            assertTrue(compose.onAllNodes(hasTestTag("update")).fetchSemanticsNodes().isEmpty())
        }
    }

    /** Waits for the system's package installer's screen to be the
     *  resumed activity. */
    private fun installerInFront(): Boolean {
        val until = System.currentTimeMillis() + WAIT
        while (System.currentTimeMillis() < until) {
            if (installerResumed()) return true
            Thread.sleep(300)
        }
        return false
    }

    /** Whether the installer is the resumed activity now (not the last
     *  one resumed: dumpsys also lists mLastResumedActivity). */
    private fun installerResumed(): Boolean =
        Device.readShell("dumpsys activity activities").lines()
            .any { Regex("""\b(topResumedActivity|mResumedActivity)""").containsMatchIn(it) && "packageinstaller" in it }

    /** Cancels the installer's screen as a person would: its own Cancel,
     *  touched through the accessibility tree (the button itself or the
     *  row holding it), else the back key; tried until the screen has gone
     *  (a touch or key sent while its window still takes focus is lost). */
    private fun cancelInstaller() {
        val ui = InstrumentationRegistry.getInstrumentation().uiAutomation
        val until = System.currentTimeMillis() + WAIT
        while (installerResumed() && System.currentTimeMillis() < until) {
            val labels = ui.rootInActiveWindow?.findAccessibilityNodeInfosByText("Cancel").orEmpty()
            val target = labels.firstNotNullOfOrNull { node ->
                generateSequence(node) { it.parent }.firstOrNull { it.isClickable }
            }
            if (target == null || !target.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK)) {
                Device.readShell("input keyevent KEYCODE_BACK")
            }
            Thread.sleep(1500)
        }
        assertTrue("the system's installer was cancelled", !installerResumed())
    }
}
