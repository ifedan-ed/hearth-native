package com.danvics.hearth.talk.platform

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.widget.Toast
import androidx.browser.customtabs.CustomTabsIntent
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Link

/** The Hearth the app is signed in to: a link to a path of Hearth's own
 *  (a card's, `[words](/files/…)`) opens there. Empty: none (the samples). */
val LocalHearthOrigin = androidx.compose.runtime.staticCompositionLocalOf { "" }

/**
 * The sign-in the screens belong to (the session's epoch): every screen
 * model's key carries it, so a model of one person's session is never
 * handed to the next person signed in within the same activity.
 */
val LocalTalkSession = androidx.compose.runtime.staticCompositionLocalOf { 0 }

/**
 * What a link in a message does (the chat's and a thread's bubbles, and a
 * held message's sheet). Nothing is fetched to show a link: Talk's chats
 * are sealed, so there is no preview of a page to draw.
 */
object Links {
    /**
     * Opens [link]: a web address in the app that owns it when one does (a
     * meeting in Talk, a file in Hearth, a video app), else in a browser
     * tab over Talk; mail, telephone and the rest go to the system. A path
     * with no host is Hearth's own, on [origin].
     */
    fun open(context: Context, link: Link, origin: String) {
        val own = link.address.startsWith("/") && !link.address.startsWith("//")
        if (own && origin.isEmpty()) return notOpened(context)
        val uri = Uri.parse(if (own) origin.trimEnd('/') + link.address else link.address)
        val web = uri.scheme.equals("https", ignoreCase = true) || uri.scheme.equals("http", ignoreCase = true)
        val view = Intent(Intent.ACTION_VIEW, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        try {
            when {
                !web -> context.startActivity(view)
                // Only an app that is not a browser may take it (API 30);
                // before that the tab's browser decides.
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && ownedByAnApp(context, view) -> Unit
                else -> CustomTabsIntent.Builder().setShowTitle(true).build().launchUrl(context, uri)
            }
        } catch (_: ActivityNotFoundException) {
            notOpened(context)
        }
    }

    private fun notOpened(context: Context) = Toast.makeText(context, R.string.link_not_opened, Toast.LENGTH_SHORT).show()

    /** Starts the app that owns [view]'s address, when one that is not a
     *  browser does. */
    private fun ownedByAnApp(context: Context, view: Intent): Boolean = try {
        context.startActivity(Intent(view).addFlags(Intent.FLAG_ACTIVITY_REQUIRE_NON_BROWSER))
        true
    } catch (_: ActivityNotFoundException) {
        false
    }

    /** The system's share sheet with [link]'s address. */
    fun share(context: Context, link: Link) {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, link.address)
        context.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}
