package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A folder made elsewhere (through Hearth's API, as the web or another
 * device makes it) appears in the folder on screen by itself: no pull,
 * no reopening. The core's one live connection hears Hearth's `files`
 * event and lists the folder again.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class FilesLiveTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.resetStandin()
        Device.signedOut()
    }

    @Test
    fun aFolderMadeElsewhereShowsByItself() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            val (status, _) = Device.web("POST", "/api/v1/files/folder", """{"path":"/Made elsewhere"}""")
            assertEquals(201, status)
            compose.row("Made elsewhere", wait = 10_000)
            Device.shot("files-live")
        }
    }
}
