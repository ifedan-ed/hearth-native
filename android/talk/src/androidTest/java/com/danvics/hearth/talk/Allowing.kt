package com.danvics.hearth.talk

import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import java.util.regex.Pattern

/** The system's permission question as a person answers it. */
object Allowing {
    private val question = Pattern.compile("com\\.(google\\.)?android\\.permissioncontroller")

    fun asked(device: UiDevice, ms: Long = 5_000): Boolean = device.wait(Until.hasObject(By.pkg(question)), ms) == true

    /** While using the app; false when nothing was asked. */
    fun allow(device: UiDevice, ms: Long = 5_000) = press(device, "permission_allow_foreground_only_button|permission_allow_button", ms)

    fun refuse(device: UiDevice, ms: Long = 5_000) = press(device, "permission_deny_button|permission_deny_and_dont_ask_again_button", ms)

    private fun press(device: UiDevice, ids: String, ms: Long): Boolean {
        val button = device.wait(Until.findObject(By.res(Pattern.compile("com\\.(google\\.)?android\\.permissioncontroller:id/($ids)"))), ms) ?: return false
        button.click()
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
