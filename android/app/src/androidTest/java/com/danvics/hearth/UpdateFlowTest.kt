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

    @After fun standin() = Device.resetStandin()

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

    private fun installerResumed(): Boolean =
        Device.readShell("dumpsys activity activities").lines().any { "ResumedActivity" in it && "packageinstaller" in it }

    /** Taps the installer's own Cancel (through the accessibility tree, as
     *  a person's tap; a back key sent while its window is still taking
     *  focus can be lost) until its screen has gone. */
    private fun cancelInstaller() {
        val ui = InstrumentationRegistry.getInstrumentation().uiAutomation
        val until = System.currentTimeMillis() + WAIT
        while (installerResumed() && System.currentTimeMillis() < until) {
            val cancel = ui.rootInActiveWindow
                ?.findAccessibilityNodeInfosByText("Cancel")
                ?.firstOrNull { it.packageName?.contains("packageinstaller") == true && it.isClickable }
            cancel?.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK)
            Thread.sleep(1000)
        }
        assertTrue("the system's installer was cancelled", !installerResumed())
    }
}
