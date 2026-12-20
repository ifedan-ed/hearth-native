package com.danvics.hearth

import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.ParcelFileDescriptor
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.app.LaunchOrigin
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.app.CoreServices
import kotlinx.coroutines.runBlocking
import java.io.File
import java.io.FileOutputStream

/**
 * What the instrumented tests share: the stand-in's address and the
 * screenshots' names from the runner's arguments, the app's core, a clean
 * start, and the two kinds of screenshot.
 *
 * Runner arguments (am instrument -e):
 *   hearthOrigin  the stand-in Hearth, as the emulator reaches it (required)
 *   shots         the screenshots' prefix: device and mode (phone-dark)
 */
object Device {
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val args get() = InstrumentationRegistry.getArguments()

    /** The stand-in Hearth. */
    val origin: String get() = args.getString("hearthOrigin") ?: error("run with -e hearthOrigin http://127.0.0.1:18990")

    private val prefix: String get() = args.getString("shots") ?: "shot"

    /** The app's core, made for the stand-in (also for what no launch
     *  names: the workers, the documents provider, the share target). */
    fun services(): CoreServices {
        LaunchOrigin.remember(instrumentation.targetContext, origin)
        return (instrumentation.targetContext.applicationContext as HearthApplication).services(origin)
    }

    /** The stand-in's tree back as it started (tests that change it). */
    fun resetStandin() {
        val c = java.net.URL("$origin/standin/reset").openConnection() as java.net.HttpURLConnection
        c.requestMethod = "POST"
        check(c.responseCode == 204) { "reset: ${c.responseCode}" }
        c.disconnect()
    }

    /** The stand-in's network: [up] false answers every call with bytes
     *  that are no HTTP (the core's Offline), until set up again. The
     *  emulator reaches the stand-in through adb's reverse tunnel, which
     *  airplane mode does not cut; this is the network off for Hearth. */
    fun network(up: Boolean) {
        check(web("POST", "/standin/network", """{"up":$up}""").first == 204) { "network" }
    }

    /** Airplane mode on the device (the system's own "no network"), so
     *  the app sees what a phone with its network off sees. */
    fun airplane(on: Boolean) {
        readShell("cmd connectivity airplane-mode ${if (on) "enable" else "disable"}")
    }

    /** A call to the stand-in as the web would make it for demo (another
     *  device of the same person): (status, body). */
    fun web(method: String, path: String, body: String? = null): Pair<Int, String> {
        val c = java.net.URL("$origin$path").openConnection() as java.net.HttpURLConnection
        c.requestMethod = method
        c.setRequestProperty("Authorization", "Bearer s-demo")
        if (body != null) {
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use { it.write(body.toByteArray()) }
        }
        val status = c.responseCode
        val text = (if (status < 400) c.inputStream else c.errorStream)?.use { it.readBytes().toString(Charsets.UTF_8) }.orEmpty()
        c.disconnect()
        return status to text
    }

    /** The stand-in wipes the device signed in as `wipe`: its calls
     *  answer 401 `device_wiped` until the next reset. */
    fun wipeStandin() {
        val c = java.net.URL("$origin/standin/wipe").openConnection() as java.net.HttpURLConnection
        c.requestMethod = "POST"
        check(c.responseCode == 204) { "wipe: ${c.responseCode}" }
        c.disconnect()
    }

    /** What the stand-in's releases offer next (releases.rs's cases). */
    fun offerRelease(case: String, build: Long) {
        val c = java.net.URL("$origin/standin/release").openConnection() as java.net.HttpURLConnection
        c.requestMethod = "POST"
        c.doOutput = true
        c.outputStream.use { it.write("""{"case":"$case","build":$build}""".toByteArray()) }
        check(c.responseCode == 204) { "release: ${c.responseCode}" }
        c.disconnect()
    }

    /** The public half of the stand-in's test release key. */
    fun releaseKey(): String {
        val text = java.net.URL("$origin/standin/release-key").readText()
        return Regex("\"key\":\"([^\"]+)\"").find(text)?.groupValues?.get(1) ?: error("no key in $text")
    }

    /** Signed in as demo without the screens (tests of the provider, the
     *  share target, the workers). */
    fun signedInDemo(): com.danvics.hearth.core.HearthInterface {
        val h = services().hearth
        runBlocking {
            signedOut()
            h.signIn("demo", "demo")
        }
        return h
    }

    /** Signed out, with nothing kept: the state a test starts from. */
    fun signedOut() {
        val h = services().hearth
        h.restoreKept()
        runBlocking { h.signOut() }
    }

    /** Starts the app on the stand-in; with [link], as that link opened
     *  in the app does (a cold start by a link); with [releaseKey], its
     *  updater trusts that key (the stand-in's test key) for this launch. */
    fun launch(link: String? = null, releaseKey: String? = null): ActivityScenario<MainActivity> {
        val ctx = instrumentation.targetContext
        val intent = Intent(ctx, MainActivity::class.java).putExtra(LaunchOrigin.EXTRA, origin)
        if (releaseKey != null) intent.putExtra(LaunchOrigin.KEY_EXTRA, releaseKey)
        if (link != null) intent.setAction(Intent.ACTION_VIEW).setData(Uri.parse(link))
        return ActivityScenario.launch(intent)
    }

    /** A link or document delivered to the running activity replaces its
     *  intent. ActivityScenario matches lifecycle events by launch intent.
     *  Keep the real intent throughout the test, then put the launch one
     *  back so close observes DESTROYED even when a check fails. */
    fun withNewIntents(test: (ActivityScenario<MainActivity>) -> Unit) {
        launch().use { scenario ->
            lateinit var started: Intent
            scenario.onActivity { started = it.intent }
            try {
                test(scenario)
            } finally {
                scenario.onActivity { it.intent = started }
            }
        }
    }

    /** Starts the app on the stand-in by one of its quick actions
     *  (shortcuts/AppShortcuts: the launcher's shortcuts fire the same
     *  intents); [path]: OPEN_FILE's file. */
    fun launchAction(action: String, path: String? = null): ActivityScenario<MainActivity> {
        val intent = Intent(instrumentation.targetContext, MainActivity::class.java).putExtra(LaunchOrigin.EXTRA, origin).setAction(action)
        if (path != null) intent.putExtra(com.danvics.hearth.shortcuts.AppShortcuts.EXTRA_PATH, path)
        return ActivityScenario.launch(intent)
    }

    /** Brings the app back over the browser tab it opened, as the
     *  launcher would: the device's shell starts the activity, and as it is
     *  singleTask the running one comes to the front. (The app cannot
     *  start itself from the background, and on tablets the tab is not
     *  always above it in one task, so the system's back is no sure way.) */
    fun backToApp(scenario: ActivityScenario<*>) {
        // Again while the browser is still opening over it (a browser's
        // first start can come to the front after the first try).
        repeat(10) {
            Thread.sleep(1000)
            if (scenario.state == Lifecycle.State.RESUMED) return
            launcherStart()
        }
        Thread.sleep(1000)
        check(scenario.state == Lifecycle.State.RESUMED) { "the app did not come back: ${scenario.state}" }
    }

    /** Brings the running singleTask activity back from the browser. */
    private fun launcherStart() {
        shell("am start -n ${instrumentation.targetContext.packageName}/.app.MainActivity --es ${LaunchOrigin.EXTRA} $origin")
    }

    /** The test's screenshot of the whole screen, system bars and all,
     *  saved in the app's external files (files/shots/<prefix>-<name>.png;
     *  the test package has none of its own on every image). */
    fun shot(name: String) {
        instrumentation.waitForIdleSync()
        // The frame on screen trails the UI thread (the keyboard's and the
        // screen changes' animations): a moment for them to settle.
        Thread.sleep(800)
        // takeScreenshot answers null now and then while the surface is
        // being replaced (a tablet's emulator, run of 2026-12-03): tried
        // again a few times before the flow fails.
        var bitmap = instrumentation.uiAutomation.takeScreenshot()
        repeat(4) {
            if (bitmap != null) return@repeat
            Thread.sleep(500)
            bitmap = instrumentation.uiAutomation.takeScreenshot()
        }
        val shot = checkNotNull(bitmap) { "no screenshot" }
        val dir = shotsDir()
        FileOutputStream(File(dir, "$prefix-$name.png")).use { shot.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    /** The emulator's own screencap at the end of a flow, in
     *  /data/local/tmp/hearth-shots/<prefix>-<name>-end.png. */
    fun screencap(name: String) {
        shell("mkdir -p /data/local/tmp/hearth-shots")
        shell("screencap -p /data/local/tmp/hearth-shots/$prefix-$name-end.png")
    }

    /** A measured budget, written beside the shots for the lane to collect. */
    fun record(name: String, ms: Double) {
        val dir = shotsDir()
        File(dir, "budgets-$prefix.txt").appendText("$name ${"%.1f".format(ms)}\n")
    }

    private fun shotsDir(): File =
        instrumentation.targetContext.getExternalFilesDir("shots") ?: error("no external files folder")

    private fun shell(cmd: String) {
        readShell(cmd)
    }

    /** What the device's shell prints for [cmd] (as the shell user: it
     *  can read /data/local/tmp, which the app cannot). */
    fun readShell(cmd: String): String {
        val fd = instrumentation.uiAutomation.executeShellCommand(cmd)
        // The command has run once its output is read to the end.
        return ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes() }.toString(Charsets.UTF_8)
    }
}
