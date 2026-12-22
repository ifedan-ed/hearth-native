package com.danvics.hearth.talk.meet

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.annotation.VisibleForTesting
import androidx.browser.customtabs.CustomTabsClient
import androidx.browser.customtabs.CustomTabsIntent
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Link
import com.danvics.hearth.talk.platform.Links

/**
 * Opens a meeting held outside Talk, over Talk: Back comes to the
 * meeting's page again. The browser asks for the camera and the microphone
 * itself.
 */
object MeetingBrowser {
    /** Tests take the address here; nothing is opened then. */
    @VisibleForTesting var seam: ((String) -> Unit)? = null

    /** A service's own address: its app when it is installed (Zoom,
     *  Teams), else a browser tab. */
    fun service(context: Context, address: String) {
        seam?.let { return it(address) }
        Links.open(context, Link(address, copy = address, shown = address), "")
    }

    /** The meeting's page on Hearth. That address is Talk's own (App
     *  Links), so the browser is named: the system would hand it back to
     *  Talk, round and round. */
    fun page(context: Context, address: String) {
        seam?.let { return it(address) }
        val browser = CustomTabsClient.getPackageName(context, null)
        try {
            if (browser != null) {
                val tab = CustomTabsIntent.Builder().setShowTitle(true).build()
                tab.intent.setPackage(browser)
                tab.launchUrl(context, Uri.parse(address))
            } else {
                // A browser without tabs: chosen as the one that opens web
                // pages, never by who claims this address.
                val open = Intent.makeMainSelectorActivity(Intent.ACTION_MAIN, Intent.CATEGORY_APP_BROWSER)
                context.startActivity(open.setData(Uri.parse(address)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(context, R.string.link_not_opened, Toast.LENGTH_SHORT).show()
        }
    }
}
