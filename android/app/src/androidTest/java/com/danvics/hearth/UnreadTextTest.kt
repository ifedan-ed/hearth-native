package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.OnDevice
import com.danvics.hearth.files.Opening
import com.danvics.hearth.files.TextViewer
import com.danvics.hearth.ui.HearthTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/** A text file whose copy on the device cannot be read: said, and not to
 *  be edited. It showed as an empty page. */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class UnreadTextTest {
    @get:Rule val compose = createComposeRule()

    @Test fun aTextFileThatCannotBeReadIsSaid() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val entry = FileEntry(
            id = 1, path = "/Gone.txt", parent = "/", name = "Gone.txt", isDir = false, size = 4, mtimeMs = 0, etag = "", mime = "text/plain",
            favourite = false, shared = "", hasPreview = false, perms = 31, onDevice = OnDevice.NO,
        )
        val gone = File(context.cacheDir, "gone-${System.nanoTime()}.txt")
        compose.setContent {
            HearthTheme(primary = "") {
                TextViewer(Opening.Text(entry, gone.path), onShare = {}, onDownload = {}, onLink = {}, onSave = {}, onClose = {})
            }
        }
        compose.waitUntilAtLeastOneExists(hasText(context.getString(R.string.file_not_read)), Flows.WAIT)
        compose.onNodeWithTag("text-viewer-edit").assertDoesNotExist()
    }
}
