package com.danvics.hearth.files

import android.content.Context
import android.net.Uri
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.transfers.Saves
import com.danvics.hearth.transfers.Uploads
import com.danvics.hearth.transfers.Work
import java.io.File

/** [FilesPlatform] on the device: MediaStore, staging, the transfers' work. */
class AndroidFilesPlatform(private val context: Context, private val core: HearthInterface) : FilesPlatform {
    override fun saveToDownloads(e: FileEntry) = Saves.save(context, core, e.path, e.name, e.mime)

    override fun upload(uris: List<Uri>, dir: String) {
        Uploads.queue(context, core, uris, dir)
    }

    override fun uploadStaged(file: File, dir: String, name: String) {
        Uploads.queueStaged(context, core, file, dir, name)
    }

    override fun saveEdit(path: String, draft: File) {
        Uploads.saveDraft(core, path, draft)
        Work.transfers(context)
    }

    override fun catchUp() {
        // A file's copy is queued at once; a folder's files by catching up.
        Work.transfers(context)
        Work.catchUp(context)
    }
}
