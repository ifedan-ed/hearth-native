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
 * sign-in. A plain 401 is a sign-out (FilesFlowTest, LiveSignOut), which
 * clears the web session and the caches too.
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

    /**
     * An ordinary sign-out (no wipe): the web screens' session and the
     * app's caches go with it, as the core's own data does; the settings
     * and the secrets' file stay.
     */
    @Test
    fun aSignOutClearsTheWebSessionAndTheCaches() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val cookies = android.webkit.CookieManager.getInstance()
        val marker = File(ctx.cacheDir, "camera/marker.jpg")
        Device.signedInDemo()
        Device.launch().use { compose.files() }
        marker.parentFile!!.mkdirs()
        marker.writeText("x")
        cookies.setCookie(Device.origin, "hearth_test=1")
        cookies.flush()
        assertTrue(cookies.getCookie(Device.origin).orEmpty().contains("hearth_test"))

        Device.signedOut()
        Device.launch().use {
            compose.until("login")
            compose.waitUntil(10_000) { !marker.exists() && cookies.getCookie(Device.origin).isNullOrEmpty() }
        }
        assertFalse("the app's cache", marker.exists())
        assertTrue("a web cookie", cookies.getCookie(Device.origin).isNullOrEmpty())
    }
}
