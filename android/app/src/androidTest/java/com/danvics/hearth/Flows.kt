package com.danvics.hearth

import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput

/** Steps the flows share. */
@OptIn(ExperimentalTestApi::class)
object Flows {
    const val WAIT = 20_000L

    /** Types [login] and [password] and signs in. */
    fun ComposeTestRule.password(login: String, password: String) {
        until("login")
        onNodeWithTag("login").performScrollTo().performTextInput(login)
        // Sent from the keyboard (its Go key), as people do: a tap on the
        // button could land while the keyboard is still moving the layout.
        onNodeWithTag("password").performScrollTo().performTextInput(password)
        onNodeWithTag("password").performImeAction()
    }

    /** Waits for the row named [name] of the folder shown. */
    fun ComposeTestRule.row(name: String) = until("row:$name")

    /** Waits for the node tagged [tag]; on a timeout the screen is kept
     *  (failed-<tag>.png) before the test fails. */
    fun ComposeTestRule.until(tag: String) {
        try {
            waitUntilExactlyOneExists(hasTestTag(tag), WAIT)
        } catch (e: ComposeTimeoutException) {
            Device.shot("failed-" + tag.replace(':', '-'))
            throw e
        }
    }

    /** Taps the top bar's back arrow, when there is one (a phone's
     *  details page; a tablet shows them beside the list). */
    fun ComposeTestRule.backIfShown() {
        val back = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext.getString(R.string.back)
        if (onAllNodes(hasContentDescription(back)).fetchSemanticsNodes().isNotEmpty()) {
            onNode(hasContentDescription(back)).performClick()
        }
    }

    /** Waits for a mark inside a row (the row merges its children's
     *  semantics, so the mark is found in the unmerged tree). */
    fun ComposeTestRule.mark(tag: String) {
        try {
            waitUntil(WAIT) { onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().size == 1 }
        } catch (e: ComposeTimeoutException) {
            Device.shot("failed-" + tag.replace(':', '-'))
            throw e
        }
    }

    /** Waits for [text] anywhere. */
    fun ComposeTestRule.text(text: String) {
        waitUntilAtLeastOneExists(hasText(text), WAIT)
    }
}
