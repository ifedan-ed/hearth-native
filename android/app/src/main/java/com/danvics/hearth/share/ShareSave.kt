package com.danvics.hearth.share

import android.app.Application
import android.content.Intent
import android.widget.Toast
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.R
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.files.OfficeDocs
import com.danvics.hearth.notes.Shared
import com.danvics.hearth.notes.ShareFolder
import com.danvics.hearth.shortcuts.AppShortcuts
import com.danvics.hearth.transfers.Uploads
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Files' Save in the share sheet. It outlives the activity's being made
 * anew (the phone turned, dark mode coming on): only the sheet's closing
 * ends it, and that is Cancel. Tied to the activity, a turn while a file
 * was still being read looked like Cancel, and nothing was uploaded.
 */
class ShareSave(private val app: Application) : AndroidViewModel(app) {
    /** At work: the streams being copied, a document brought. */
    var busy by mutableStateOf(false)
        private set

    /** Everything is handed over: the sheet closes. */
    var done by mutableStateOf(false)
        private set

    /** How many of the share's files are queued already: a Save that
     *  failed after them goes on with the rest, never sending one twice. */
    private var queued = 0

    /** The streams copied and queued into [dir] while the sheet is open
     *  (the sender's grant goes with it), then "Uploading"; one office
     *  document brought into [dir] and opened in Office. A failure is said
     *  and the sheet stays. */
    internal fun save(core: HearthInterface, shared: Shared.Items, dir: String) {
        if (busy || done) return
        busy = true
        viewModelScope.launch {
            try {
                if (shared.office) {
                    val s = shared.streams.single()
                    val made = OfficeDocs.bring(app, core, s.uri, s.name, dir)
                    app.startActivity(AppShortcuts.openFile(app, made.path).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                } else {
                    val rest = shared.streams.drop(queued)
                    withContext(Dispatchers.IO) {
                        // Cancel while a file is still being read (slow, from
                        // the network): it is not uploaded after all.
                        Uploads.queueShared(app, core, rest.map { it.uri }, dir, rest.map { it.name }, { isActive }) { queued++ }
                    }
                    Toast.makeText(app, R.string.uploading, Toast.LENGTH_SHORT).show()
                }
                ShareFolder.remember(app, dir)
                done = true
            } catch (e: CoreException) {
                Toast.makeText(app, e.words(), Toast.LENGTH_LONG).show()
            } catch (e: java.io.IOException) {
                Toast.makeText(app, e.message ?: app.getString(R.string.failed), Toast.LENGTH_LONG).show()
            } finally {
                busy = false
            }
        }
    }
}
