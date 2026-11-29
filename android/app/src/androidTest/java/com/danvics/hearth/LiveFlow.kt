package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.backIfShown
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.core.CoreException
import kotlinx.coroutines.runBlocking
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not part of the suite: the emulator lane's `live` step against a real
 * Hearth (runner argument hearthOrigin) with a temporary account. Its
 * username and password are read from /data/local/tmp/hearth-live (two
 * lines, put there by the lane and removed after), never from arguments
 * or the log. It signs in, waits for the Files root (the
 * test account has Documents, Notes (with Shopping.txt), Photos and
 * Welcome.txt), times listing the root from Hearth, opens Notes, Apps and one web
 * screen through a ticket, and leaves the app signed in for the lane's
 * cold start; LiveSignOut ends the session.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveFlow {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @Test
    fun signInFilesAppsAndAWebScreen() {
        val (user, password) = Device.readShell("cat /data/local/tmp/hearth-live").lines()
        Device.launch().use {
            compose.until("login")
            compose.onNodeWithTag("login").performScrollTo().performTextInput(user)
            compose.onNodeWithTag("password").performScrollTo().performTextInput(password)
            compose.onNodeWithTag("password").performImeAction()
            compose.until("home")
            Thread.sleep(3_000)
            Device.shot("live-home")
            compose.files()
            for (name in listOf("Documents", "Notes", "Photos", "Welcome.txt")) compose.row(name)
            Device.shot("live-files")
            recordListing()
            compose.openRow("Notes")
            compose.row("Shopping.txt")
            Device.shot("live-notes")
            compose.backIfShown()
            compose.row("Documents")

            // More's list on phones (tablets list every app in the sidebar).
            if (compose.onAllNodes(hasTestTag("nav:more")).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("nav:more").performClick()
                compose.until("more")
                Device.shot("live-more")
            }
            compose.onNodeWithTag("nav:mail").performClick()
            compose.until("web-page")
            // The ticket's exchange and the web app's first page.
            Thread.sleep(8_000)
            Device.shot("live-web")
            Device.screencap("live")
        }
    }

    /**
     * Listing the root on Hearth, five times a second apart: the network
     * listing alone. A refusal (Hearth answered 503 once under the test's
     * load) is counted and recorded, not taken as the screen failing.
     */
    private fun recordListing() = runBlocking {
        val h = Device.services().hearth
        var refused = 0
        val ms = (1..5).mapNotNull {
            Thread.sleep(1000)
            val t0 = System.nanoTime()
            try {
                h.refreshFolder("/")
                (System.nanoTime() - t0) / 1e6
            } catch (e: CoreException.Refused) {
                refused++
                null
            }
        }.sorted()
        if (ms.isNotEmpty()) Device.record("live-list-root-median", ms[ms.size / 2])
        Device.record("live-list-root-refused", refused.toDouble())
    }
}

/** The lane's last live step: the temporary account's session ended. */
@RunWith(AndroidJUnit4::class)
class LiveSignOut {
    @Test
    fun signOut() = Device.signedOut()
}
