package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.backIfShown
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.row
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not a test of its own: the emulator lane's preparation for the cold
 * start budget. It signs in as demo, lists / and /Big, and leaves the app
 * signed in with that cache; the lane then measures `am start` on the
 * benchmark build installed over it. The lane runs it alone
 * (`-e class`) and leaves it out of the suite (`-e notClass`).
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class StartupPrepare {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @Test
    fun signInAndCache() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            compose.openRow("Big")
            compose.row("folder 00000")
            compose.backIfShown()
            compose.row("Documents")
        }
    }
}
