package com.danvics.hearth.talk.meet

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.annotation.VisibleForTesting
import androidx.browser.customtabs.CustomTabsClient
import androidx.browser.customtabs.CustomTabsIntent

/**
 * Passes a meeting held on another service to its page on the web. That
 * address is Talk's own (App Links), so the browser is named: the system
 * would hand it back to Talk, round and round.
 */
object MeetingBrowser {
    /** Tests take the address here; nothing is opened then. */
    @VisibleForTesting var seam: ((String) -> Unit)? = null

    /** Opens [address]; false when the phone has no browser. */
    fun open(context: Context, address: String): Boolean {
        seam?.let { it(address); return true }
        val browser = CustomTabsClient.getPackageName(context, null)
        return try {
            if (browser != null) {
                val tab = CustomTabsIntent.Builder().setShowTitle(true).build()
                tab.intent.setPackage(browser)
                tab.launchUrl(context, Uri.parse(address))
            } else {
                // A browser without tabs: the selector picks an app for any
                // https address, never by who claims this one.
                val view = Intent(Intent.ACTION_VIEW, Uri.parse(address)).addCategory(Intent.CATEGORY_BROWSABLE)
                view.selector = Intent(Intent.ACTION_VIEW, Uri.parse("https://")).addCategory(Intent.CATEGORY_BROWSABLE)
                context.startActivity(view)
            }
            true
        } catch (_: ActivityNotFoundException) {
            false
        }
    }
}
