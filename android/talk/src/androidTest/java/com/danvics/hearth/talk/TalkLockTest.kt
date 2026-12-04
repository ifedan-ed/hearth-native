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
     *  shows, not the chats. Skipped on a device set up with no lock screen. */
    @Test
    fun lockedWithNoCallTalkIsNotOnTheScreen() {
        val device = UiDevice.getInstance(instrumentation)
        val keyguard = ctx.getSystemService(KeyguardManager::class.java)
        Shots.samples().use {
            compose.until("row:Grace Bello")
            try {
                device.sleep()
                Thread.sleep(2_000)
                device.wakeUp()
                Thread.sleep(2_000)
                assumeTrue("a lock screen on this device", keyguard.isKeyguardLocked)
                Shots.shot("locked")
                assertFalse("Talk shows over the lock screen", device.hasObject(By.pkg(ctx.packageName)))
            } finally {
                device.wakeUp()
                device.executeShellCommand("wm dismiss-keyguard")
                Thread.sleep(1_000)
            }
        }
    }
}
