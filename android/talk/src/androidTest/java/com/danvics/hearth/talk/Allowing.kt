package com.danvics.hearth.talk

import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import java.util.regex.Pattern

/** The system's permission question as a person answers it. */
object Allowing {
    private val question = Pattern.compile("com\\.(google\\.)?android\\.permissioncontroller")

    fun asked(device: UiDevice, ms: Long = 5_000): Boolean {
        clear(device)
        return device.wait(Until.hasObject(By.pkg(question)), ms) == true
    }

    /** Another app's "isn't responding" (a loaded emulator's launcher), which
     *  covers the screen and takes every touch: put away. */
    fun clear(device: UiDevice) {
        val until = System.currentTimeMillis() + 10_000
        while (covered(device) && System.currentTimeMillis() < until) {
            device.findObject(By.res("android:id/aerr_wait"))?.click()
            device.waitForIdle()
        }
        check(!covered(device)) { "another app's dialog stays over Talk" }
    }

    /** Whether such a dialog is up: a touch then says nothing about Talk. */
    fun covered(device: UiDevice): Boolean = device.hasObject(By.res("android:id/aerr_wait"))

    /** While using the app; false when nothing was asked. */
    fun allow(device: UiDevice, ms: Long = 5_000) = press(device, "permission_allow_foreground_only_button|permission_allow_button", ms)

    fun refuse(device: UiDevice, ms: Long = 5_000) = press(device, "permission_deny_button|permission_deny_and_dont_ask_again_button", ms)

    private fun press(device: UiDevice, ids: String, ms: Long): Boolean {
        clear(device)
        val button = device.wait(Until.findObject(By.res(Pattern.compile("com\\.(google\\.)?android\\.permissioncontroller:id/($ids)"))), ms) ?: return false
        // A touch on a question that is only just opening is lost, and the
        // question stays: pressed once it has been still for a second.
        var was = button.visibleBounds
        var since = System.currentTimeMillis()
        while (System.currentTimeMillis() - since < 1_000) {
            Thread.sleep(100)
            val now = button.visibleBounds
            if (now != was) since = System.currentTimeMillis()
            was = now
        }
        button.click()
        // Gone, so Talk is in front again (its screens cannot be read behind it).
        device.wait(Until.gone(By.pkg(question)), 5_000)
        device.waitForIdle()
        return true
    }

    /** Answers every question that comes ([ms] for the first), the microphone's
     *  and then the camera's. */
    fun allowAll(device: UiDevice, ms: Long = 5_000) {
        var wait = ms
        while (allow(device, wait)) wait = 2_000
    }
}
