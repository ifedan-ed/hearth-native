package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.MailedCodeTest.Companion.sendCode
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not a test of its own: the emulator lane's preparation for opening a
 * mailed sign-in link with am start. Signed out, it asks for a code for
 * demo@example.org and leaves the app waiting for it; the lane then opens
 * the link as the mail would. The lane runs it alone and leaves it out of
 * the suite, as StartupPrepare.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class MailedCodeStart {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @Test
    fun startCode() {
        Device.launch().use { compose.sendCode() }
    }
}
