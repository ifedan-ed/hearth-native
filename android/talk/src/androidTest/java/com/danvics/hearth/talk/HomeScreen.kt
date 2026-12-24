package com.danvics.hearth.talk

import android.graphics.Point
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.test.platform.app.InstrumentationRegistry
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

    /** The home screen as on a new phone: what an earlier run put there is
     *  gone (the tests run several times on one emulator). */
    fun fresh(kind: String) {
        device.executeShellCommand("pm clear ${device.launcherPackageName}")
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

    /** The home screen in front, on the page that has an icon named
     *  [name]: that icon, or null when no page has one. */
    fun icon(name: String): UiObject2? {
        val launcher = device.launcherPackageName
        val named = By.pkg(launcher).text(name)
        device.pressHome()
        device.wait(Until.hasObject(By.pkg(launcher).depth(0)), 10_000)
        // The launcher's icons follow a change a moment later.
        device.wait(Until.findObject(named), 4_000)?.let { return it }
        repeat(2) {
            val size = Point(device.displayWidth, device.displayHeight)
            device.swipe(size.x * 9 / 10, size.y / 2, size.x / 10, size.y / 2, 20)
            device.wait(Until.findObject(named), 2_000)?.let { return it }
        }
        return null
    }
}
