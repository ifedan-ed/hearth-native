package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Signing in with a mailed code: typed, and by a link from another device. */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class MailedCodeTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @Test
    fun typedCode() {
        Device.launch().use {
            compose.sendCode()
            Device.shot("mailed-code")
            compose.onNodeWithTag("code").performScrollTo().performTextInput("123456")
            compose.onNodeWithTag("code").performImeAction()
            compose.files()
            compose.row("Documents")
            Device.screencap("mailed-code")
        }
    }

    /** A link whose state is not this device's (none was started here):
     *  its code is shown, and "Sign in here" signs in. */
    @Test
    fun linkFromAnotherDevice() {
        Device.launch("${Device.origin}/app/signin/code#a=demo%40example.org&c=123456&s=not-this-device").use {
            compose.until("other-device-code")
            Device.shot("other-device")
            compose.onNodeWithTag("sign-in-here").performScrollTo().performClick()
            compose.files()
            compose.row("Documents")
            Device.screencap("other-device")
        }
    }

    companion object {
        /** The mailed-code way in, the address, and the code sent. */
        fun ComposeTestRule.sendCode() {
            until("email-code")
            onNodeWithTag("email-code").performScrollTo().performClick()
            onNodeWithTag("address").performScrollTo().performTextInput("demo@example.org")
            // Sent from the keyboard (its Send key), as the password is: a
            // tap on the button can land while the keyboard still moves it.
            onNodeWithTag("address").performImeAction()
            until("code")
        }
    }
}
