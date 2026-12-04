package com.danvics.hearth.talk

import android.app.KeyguardManager
import android.content.ComponentName
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import com.danvics.hearth.talk.app.TalkActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Hearth Talk and the lock screen: with no call, nothing of Talk shows
 * over it. (What shows there during a call is LockScreenTest's rule.)
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class TalkLockTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val ctx get() = instrumentation.targetContext

    /** The activity is never over the lock screen by its manifest: only
     *  the activity itself sets that, for a call. */
    @Test
    fun theManifestNeverPutsTalkOverTheLockScreen() {
        val info = ctx.packageManager.getActivityInfo(ComponentName(ctx, TalkActivity::class.java), 0)
        // ActivityInfo.FLAG_SHOW_WHEN_LOCKED and FLAG_TURN_SCREEN_ON (not
        // in the public API; their values are the platform's).
        assertEquals("showWhenLocked", 0, info.flags and 0x800000)
        assertEquals("turnScreenOn", 0, info.flags and 0x1000000)
    }

    /** Talk in front, the phone locked and woken: the lock screen is what
     *  shows, not the chats. The test gives the device a PIN for its length
     *  (an emulator has no lock screen of its own) and takes it away after. */
    @Test
    fun lockedWithNoCallTalkIsNotOnTheScreen() {
        val device = UiDevice.getInstance(instrumentation)
        val keyguard = ctx.getSystemService(KeyguardManager::class.java)
        Shots.samples().use {
            compose.until("row:Grace Bello")
            try {
                device.executeShellCommand("locksettings set-pin $PIN")
                device.sleep()
                Thread.sleep(2_000)
                device.wakeUp()
                Thread.sleep(2_000)
                assumeTrue("a lock screen on this device", keyguard.isKeyguardLocked)
                assertFalse("Talk shows over the lock screen", device.hasObject(By.pkg(ctx.packageName)))
            } finally {
                // No PIN again, the screen on and the lock screen away, so
                // the flows after this one start as they always do.
                device.executeShellCommand("locksettings clear --old $PIN")
                device.wakeUp()
                device.executeShellCommand("wm dismiss-keyguard")
                Thread.sleep(1_000)
                check(!keyguard.isKeyguardLocked) { "the device stayed locked after the lock test" }
            }
        }
    }

    private companion object {
        /** The PIN the lock test sets and clears. */
        const val PIN = "1357"
    }
}
