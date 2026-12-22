package com.danvics.hearth.links

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri

/**
 * Opens a link of Hearth's that has no place in this app ([LinkRouter]
 * answers null: /meet, /mail, /admin): a meeting in Hearth Talk when it is
 * installed, anything else, and a meeting without Talk, in the browser. A
 * tapped notification's link ends here too, so none leads nowhere.
 */
object OutsideLinks {
    /** Whether [address] is a meeting's page (/meet/<token>), Talk's to open. */
    fun isMeeting(address: String): Boolean = MEETING.containsMatchIn(address)

    /** Opens [address] (whole, https on Hearth). */
    fun open(context: Context, address: String) {
        val view = Intent(Intent.ACTION_VIEW, Uri.parse(address)).addCategory(Intent.CATEGORY_BROWSABLE).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        // Named, not left to the system: a phone that has not verified
        // Talk's links would open the browser. A Talk too old to know
        // meetings has no screen for it, and the browser is next.
        if (isMeeting(address) && start(context, Intent(view).setPackage(TalkHandoff.PACKAGE))) return
        // The selector picks a browser (an app for any https address), so
        // the link never comes back to this app.
        view.selector = Intent(Intent.ACTION_VIEW, Uri.parse("https://")).addCategory(Intent.CATEGORY_BROWSABLE)
        start(context, view)
    }

    /** Whether something took [intent]. */
    private fun start(context: Context, intent: Intent): Boolean = try {
        context.startActivity(intent)
        true
    } catch (e: ActivityNotFoundException) {
        false
    }

    private val MEETING = Regex("^https?://[^/?#]+/meet/[^/?#]+")
}
