package com.danvics.hearth.platform

import android.content.Context
import android.os.Handler
import android.os.Looper
import com.danvics.hearth.aloud.Aloud
import com.danvics.hearth.notes.InkSaves
import com.danvics.hearth.push.Notifications

/**
 * What Hearth keeps of the signed-in person outside the core, in the
 * process, in small settings files and on the shade: gone at every end of
 * a session, by the person or by Hearth, a screen shown or not, so nobody
 * who signs in after them meets it. (The web session, the caches and the
 * launcher's shortcuts are HearthRoot's, a wipe's are DeviceWipe's.) Doing
 * it again harms nothing. Not for the main thread.
 */
object SessionEnd {
    /** Settings files that name the person's folders and files: the folders
     *  last shared, brought and scanned to, and the downloads on their way
     *  to Downloads (by the transfer's number, which starts again for the
     *  next account). */
    private val FILES = listOf("share", "office", "scan", "hearth-saves")

    fun run(context: Context) {
        Notifications.badge(context, 0)
        FILES.forEach { context.getSharedPreferences(it, Context.MODE_PRIVATE).edit().clear().commit() }
        InkSaves.clear()
        // The player is the main thread's.
        Handler(Looper.getMainLooper()).post { Aloud.stop() }
    }
}
