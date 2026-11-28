package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput

/** Steps the flows share. */
@OptIn(ExperimentalTestApi::class)
object Flows {
    const val WAIT = 20_000L

    /** Types [login] and [password] and signs in. */
    fun ComposeTestRule.password(login: String, password: String) {
        waitUntilExactlyOneExists(hasTestTag("login"), WAIT)
        onNodeWithTag("login").performScrollTo().performTextInput(login)
        onNodeWithTag("password").performScrollTo().performTextInput(password)
        onNodeWithTag("sign-in").performScrollTo().performClick()
    }

    /** Waits for the row named [name] of the folder shown. */
    fun ComposeTestRule.row(name: String) {
        waitUntilExactlyOneExists(hasTestTag("row:$name"), WAIT)
    }

    /** Taps the top bar's back arrow, when there is one (a phone's
     *  details page; a tablet shows them beside the list). */
    fun ComposeTestRule.backIfShown() {
        val back = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext.getString(R.string.back)
        if (onAllNodes(hasContentDescription(back)).fetchSemanticsNodes().isNotEmpty()) {
            onNode(hasContentDescription(back)).performClick()
        }
    }

    /** Waits for [text] anywhere. */
    fun ComposeTestRule.text(text: String) {
        waitUntilAtLeastOneExists(hasText(text), WAIT)
    }
}
