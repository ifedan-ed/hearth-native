package com.danvics.hearth.talk

import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import java.util.regex.Pattern

/** The emulator's own home screen: a shortcut put on it, through the
 *  launcher's own question, and what is then read under the icons. */
object HomeScreen {
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val context get() = instrumentation.targetContext
    private val device get() = UiDevice.getInstance(instrumentation)

    /** The launcher's package, from the shell: the app itself may not see
     *  it, and UiDevice then names the system's settings. */
    private val launcher: String by lazy {
        device.executeShellCommand("cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME")
            .trim().lines().last().substringBefore('/')
    }

    /** The home screen as on a new phone: what an earlier run put there is
     *  gone (the tests run several times on one emulator). */
    fun fresh(kind: String) {
        device.executeShellCommand("pm clear ${launcher}")
        device.pressHome()
        val end = android.os.SystemClock.uptimeMillis() + 20_000
        while (pins(kind).isNotEmpty()) {
            check(android.os.SystemClock.uptimeMillis() < end) { "an earlier run's shortcuts stayed" }
            Thread.sleep(200)
        }
    }

    /** The shortcuts on the home screen as Android keeps them, of the ids
     *  that begin with [kind]. */
    fun pins(kind: String): List<ShortcutInfoCompat> =
        ShortcutManagerCompat.getShortcuts(context, ShortcutManagerCompat.FLAG_MATCH_PINNED).filter { it.id.startsWith(kind) }

    /** Puts the app's own shortcut [id] on the home screen, as dragging it
     *  out of the icon's menu does. The app is in front. */
    fun pin(id: String) {
        val info = ShortcutManagerCompat.getDynamicShortcuts(context).first { it.id == id }
        check(ShortcutManagerCompat.requestPinShortcut(context, info, null)) { "the launcher takes no shortcuts" }
        val add = device.wait(Until.findObject(By.text(Pattern.compile("add to home screen", Pattern.CASE_INSENSITIVE)).clickable(true)), 15_000)
        checkNotNull(add) { "the launcher did not ask" }.click()
        val end = android.os.SystemClock.uptimeMillis() + 15_000
        while (pins(id).isEmpty()) {
            check(android.os.SystemClock.uptimeMillis() < end) { "not on the home screen" }
            Thread.sleep(200)
        }
    }

    /** The home screen in front, on the page that has an icon called
     *  [name], under it or aloud (a greyed one is read out with a word
     *  more): that icon, or null when no page has one. */
    fun icon(name: String): UiObject2? {
        device.pressHome()
        device.wait(Until.hasObject(By.pkg(launcher).depth(0)), 10_000)
        // The launcher's icons follow a change a moment later.
        find(name, 5_000)?.let { return it }
        repeat(2) {
            device.swipe(device.displayWidth * 9 / 10, device.displayHeight / 2, device.displayWidth / 10, device.displayHeight / 2, 20)
            find(name, 2_000)?.let { return it }
        }
        return null
    }

    /** Taps [icon] and waits for the app in front: before it is, a test
     *  that asks for its screens fails at once. (Asked of the activity, not
     *  of what is on the screen: a tablet's launcher, new, lays its hint
     *  about the taskbar over the first app opened.) */
    fun open(icon: UiObject2) {
        icon.click()
        val end = android.os.SystemClock.uptimeMillis() + 20_000
        var front = false
        while (!front) {
            check(android.os.SystemClock.uptimeMillis() < end) { "the icon did not open the app" }
            Thread.sleep(200)
            instrumentation.runOnMainSync {
                front = ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED).isNotEmpty()
            }
        }
    }

    private fun find(name: String, forMs: Long): UiObject2? {
        val word = Regex("(^|\\W)${Regex.escape(name)}(\\W|$)")
        val end = android.os.SystemClock.uptimeMillis() + forMs
        while (true) {
            for (o in device.findObjects(By.pkg(launcher))) {
                val hit = runCatching { word.containsMatchIn(o.text.orEmpty()) || word.containsMatchIn(o.contentDescription.orEmpty()) }
                if (hit.getOrDefault(false)) return o
            }
            if (android.os.SystemClock.uptimeMillis() > end) return null
            Thread.sleep(200)
        }
    }

    /** Everything on the screen that has a name, for a failure's words. */
    fun seen(): String = device.findObjects(By.pkg(Pattern.compile(".*"))).mapNotNull { o ->
        runCatching { listOfNotNull(o.applicationPackage, o.text, o.contentDescription).takeIf { it.size > 1 }?.joinToString("|") }.getOrNull()
    }.joinToString("; ", "launcher ${launcher}: ")
}
