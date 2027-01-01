package com.danvics.hearth.talk.platform

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.IntentCompat
import androidx.lifecycle.ViewModel
import kotlinx.coroutines.flow.MutableStateFlow

/**
 * What another app shared to Talk from the share sheet: [text] for the
 * chat's field ("": none) and [files] to attach. [refused]: some of the
 * files are not another app's to give ([takes]). [to] is the chat chosen
 * for it, null until one is.
 */
data class Shared(val text: String, val files: List<Uri>, val refused: Boolean = false, val to: Long? = null) {
    val isEmpty: Boolean get() = text.isEmpty() && files.isEmpty()

    companion object {
        /** The share [intent] carries; null when it is none, or an old one
         *  come back with Talk opened from the recent apps. */
        fun of(context: Context, intent: Intent): Shared? {
            if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return null
            val streams = when (intent.action) {
                Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
                Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
                else -> return null
            }
            val files = streams.filter { uri ->
                takes(uri.scheme, uri.authority) { context.packageManager.resolveContentProvider(it, 0)?.packageName == context.packageName }
            }
            return Shared(words(intent.getCharSequenceExtra(Intent.EXTRA_TEXT), intent.getStringExtra(Intent.EXTRA_SUBJECT)), files, refused = files.size < streams.size)
        }

        /** The words for the field: the text (a page's address, as browsers
         *  share it), or the subject when there is no text. */
        fun words(text: CharSequence?, subject: String?): String = text?.toString()?.trim().orEmpty().ifEmpty { subject?.trim().orEmpty() }

        /**
         * Whether a shared address is taken: another app's content alone.
         * A file's path, or one of Talk's own providers ([own]), would have
         * Talk read its private files for whoever named them. The system
         * drops a user's number before the authority ("0@..."), so it is
         * dropped here too.
         */
        fun takes(scheme: String?, authority: String?, own: (String) -> Boolean): Boolean =
            scheme == "content" && !authority.isNullOrEmpty() && !own(authority.substringAfterLast('@'))
    }
}

/**
 * The share waiting for its chat, through a sign-in when need be. The
 * activity's own (a ViewModel): the right to read the files ends with the
 * activity, and so does this; turning the screen ends neither.
 */
class Shares : ViewModel() {
    val waiting = MutableStateFlow<Shared?>(null)
}
