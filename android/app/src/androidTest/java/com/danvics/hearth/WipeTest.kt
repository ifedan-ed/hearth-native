package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.push.Notifications
import com.danvics.hearth.push.PushService
import com.google.firebase.messaging.RemoteMessage
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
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

    private val ctx get() = InstrumentationRegistry.getInstrumentation().targetContext

    private fun prefs(name: String) = ctx.getSharedPreferences(name, android.content.Context.MODE_PRIVATE)

    /** Settings files that name the person's folders and files. */
    private val named = listOf("share", "office", "scan", "hearth-saves")

    /** The person's traces: one of Hearth's notifications on the shade, the
     *  folders last shared, brought and scanned to, a download on its way. */
    private fun leave() {
        Device.readShell("pm grant ${ctx.packageName} android.permission.POST_NOTIFICATIONS")
        Notifications.channel(ctx)
        Notifications.show(ctx, 3, 0, "Ada shared a file", "Diagnosis.pdf", "/files/all")
        compose.waitUntil(10_000) { "notification" in left() }
        named.forEach { prefs(it).edit().putString("last-folder", "/Ada/Private").commit() }
    }

    private fun left(): List<String> {
        val shown = ctx.getSystemService(android.app.NotificationManager::class.java).activeNotifications.filter { it.tag == "n3" }
        return shown.map { "notification" } + named.filter { prefs(it).all.isNotEmpty() }
    }

    /** Sign-in is on the screen, and what goes with the session had its time. */
    private fun signInShows() = Device.launch().use {
        compose.until("login")
        runCatching { compose.waitUntil(10_000) { left().isEmpty() } }
    }

    /** The next person to sign in meets nothing of the last one. */
    @Test
    fun aSignOutLeavesNothingForTheNextPerson() {
        Device.signedInDemo()
        Device.launch().use { compose.files() }
        leave()
        Device.signedOut()
        signInShows()
        assertEquals(emptyList<String>(), left())
    }

    /** Nor after a wipe, whose settings do not come back with the next
     *  change of one. */
    @Test
    fun aWipedDevicesTracesDoNotComeBack() {
        Device.launch().use {
            compose.password("wipe", "wipe")
            compose.files()
        }
        leave()
        val held = prefs("signing").also { it.edit().putString("of-the-last", "x").commit() }
        Device.wipeStandin()
        signInShows()
        assertEquals(emptyList<String>(), left())
        held.edit().putBoolean("nameDate", true).commit()
        assertFalse("a wiped setting came back", prefs("signing").contains("of-the-last"))
    }

    /** A push that arrives after the session ended is nobody's here, nor
     *  one that names another account. */
    @Test
    fun aPushWithNobodySignedInIsNotShown() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val manager = ctx.getSystemService(android.app.NotificationManager::class.java)
        Device.readShell("pm grant ${ctx.packageName} android.permission.POST_NOTIFICATIONS")
        Notifications.channel(ctx)
        manager.cancelAll()
        val service = PushService()
        android.content.ContextWrapper::class.java.getDeclaredMethod("attachBaseContext", android.content.Context::class.java)
            .apply { isAccessible = true }.invoke(service, ctx.applicationContext)
        fun push(id: Int, account: Int? = null) = service.onMessageReceived(RemoteMessage(android.os.Bundle().apply {
            account?.let { putString("account", "$it") }
            putString("google.message_id", "m$id")
            putString("id", "$id")
            putString("title", "Ada shared a file")
            putString("body", "Diagnosis.pdf")
        }))
        fun shown() = manager.activeNotifications.mapNotNull { it.tag }
        Device.signedInDemo()
        push(3)
        compose.waitUntil(10_000) { "n3" in shown() }
        // Nor is one of another account (demo is 1), whose session goes on
        // on Hearth after a sign-out made offline; one's own is.
        push(4, account = 2)
        push(5, account = 1)
        compose.waitUntil(10_000) { "n5" in shown() }
        assertFalse("another account's shown", "n4" in shown())
        manager.cancelAll()
        Device.signedOut()
        push(1)
        Thread.sleep(2_000)
        assertFalse("shown with nobody signed in", "n1" in shown())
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
