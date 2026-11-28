package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.text
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Signing in with a second factor, and the errors on the way. */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class TwoFactorFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @Test
    fun wrongCodeThenAuthenticatorCode() {
        Device.launch().use {
            compose.password("twofa", "twofa")
            compose.waitUntilExactlyOneExists(hasTestTag("code"), WAIT)
            Device.shot("second-factor")
            compose.onNodeWithTag("code").performScrollTo().performTextReplacement("000000")
            compose.onNodeWithTag("verify").performScrollTo().performClick()
            compose.text("Wrong code")
            Device.shot("second-factor-error")
            compose.onNodeWithTag("code").performScrollTo().performTextReplacement("123456")
            compose.onNodeWithTag("verify").performScrollTo().performClick()
            compose.row("Documents")
            Device.screencap("twofa")
        }
    }

    @Test
    fun backupCode() {
        Device.launch().use {
            compose.password("twofa", "twofa")
            compose.waitUntilExactlyOneExists(hasTestTag("factor:backup_code"), WAIT)
            compose.onNodeWithTag("factor:backup_code").performClick()
            compose.onNodeWithTag("code").performScrollTo().performTextReplacement("backupcode")
            Device.shot("backup-code")
            compose.onNodeWithTag("verify").performScrollTo().performClick()
            compose.row("Documents")
            Device.screencap("backup")
        }
    }

    @Test
    fun wrongPassword() {
        Device.launch().use {
            compose.password("demo", "wrong")
            compose.text("Wrong username or password")
            Device.shot("wrong-password")
            Device.screencap("wrong-password")
        }
    }
}
