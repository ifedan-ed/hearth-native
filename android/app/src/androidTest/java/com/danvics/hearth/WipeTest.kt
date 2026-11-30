package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import java.io.File
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Hearth's remote wipe (O9): once the stand-in answers 401 `device_wiped`,
 * the next start deletes everything the app holds for the account (the
 * core's store and copies, the secrets file, caches, settings) and shows
 * sign-in. A plain 401 is a sign-out (FilesFlowTest, LiveSignOut).
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class WipeTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @After fun standin() = Device.resetStandin()

    @Test
    fun aWipedDeviceKeepsNothing() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        // The core's folder for the stand-in (one folder per server).
        val folder = com.danvics.hearth.signin.ServerAddress.folder(Device.origin, BuildConfig.HEARTH_ORIGIN, "core")
        val core = File(ctx.noBackupFilesDir, folder)
        val secrets = File(ctx.noBackupFilesDir, "secrets.bin")
        val marker = File(ctx.cacheDir, "camera/marker.jpg")
        Device.launch().use {
            // The stand-in's account for wipes (demo's files): tests beside
            // it keep their sessions.
            compose.password("wipe", "wipe")
            compose.files()
            compose.row("Documents")
        }
        marker.parentFile!!.mkdirs()
        marker.writeText("x")
        assertTrue(core.listFiles().orEmpty().any { it.name.startsWith("account-") })
        assertTrue(secrets.exists())

        Device.wipeStandin()
        Device.launch().use {
            compose.until("login")
            Device.shot("wiped")
        }
        assertFalse("the core's account data", core.listFiles().orEmpty().any { it.name.startsWith("account-") })
        assertFalse("the sealed secrets", secrets.exists())
        assertFalse("the app's cache", marker.exists())
    }
}
