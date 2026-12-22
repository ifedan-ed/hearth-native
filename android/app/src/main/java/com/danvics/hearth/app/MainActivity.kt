package com.danvics.hearth.app

import com.danvics.hearth.R
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import com.danvics.hearth.links.LinkModel
import com.danvics.hearth.links.LinkRouter
import com.danvics.hearth.links.LinkRoute
import com.danvics.hearth.platform.CredentialManagerPasskeys
import com.danvics.hearth.shortcuts.AppShortcuts
import com.danvics.hearth.ui.tagsAsIds
import androidx.compose.ui.Modifier

/**
 * The one activity (singleTask: a link opened while the app runs arrives
 * in onNewIntent, not in a second copy). Edge to edge (the system bars
 * over the app's own surfaces); everything else is Compose, in
 * [HearthRoot]. An opened Hearth link is read by [LinkRouter], a quick
 * action from the launcher by [AppShortcuts], and left with [LinkModel]
 * for the screens to follow.
 */
class MainActivity : ComponentActivity() {
    private val links: LinkModel by viewModels()
    private lateinit var router: LinkRouter

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        Timings.mark("start-activity")
        // No server typed yet: the Server screen; the activity is made
        // again once one is kept.
        val origin = LaunchOrigin.of(this, intent) ?: run {
            setContent { com.danvics.hearth.ui.ToolIds { com.danvics.hearth.signin.ServerScreen(com.danvics.hearth.ui.AppIconLayers(R.drawable.ic_launcher_background, R.drawable.ic_launcher_foreground), onKept = ::recreate) } }
            return
        }
        LaunchOrigin.remember(this, origin)
        LaunchOrigin.rememberKey(this, intent)
        // The core is made beside the first frame, not before it (plan
        // 5.4): making it on this thread held the first composition back
        // by 150 to 200 ms, and the first frame's own cost (the window's
        // first draw) then came after it instead of alongside. Until the
        // core is there the window's ground shows (the theme's colour, no
        // flash); a core made earlier (a turned screen, a worker) is used
        // at once.
        val app = application as HearthApplication
        val made = app.madeFor(origin)
        val making = if (made == null) lifecycleScope.async(Dispatchers.Default) { app.services(origin) } else null
        // Changes made offline, kept folders and transfers: brought up to
        // date in the background whenever there is a network.
        com.danvics.hearth.transfers.Work.catchUp(this)
        router = LinkRouter(origin)
        // A recreated activity (rotation) already took its link.
        if (savedInstanceState == null) take(intent)
        val passkeys = CredentialManagerPasskeys(this)
        setContent {
            val services by produceState(made) { if (value == null) value = making?.await() }
            services?.let { com.danvics.hearth.ui.ToolIds { HearthRoot(it, passkeys, links) } }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        take(intent)
    }

    /** A quick action's route (the launcher's shortcuts, New task among
     *  them), an office document another app hands over, or the link
     *  [intent] opens, if it is one of this Hearth's; a link of Hearth's
     *  with no place in the app (/mail) goes on to the browser. */
    private fun take(intent: Intent) {
        AppShortcuts.routeOf(intent)?.let { links.offer(it); return }
        // A tapped notification: the push's link, a path on this Hearth
        // (Android starts the app with the push's data when it showed the
        // notification itself, before the app did; push/Notifications now).
        // Tapped, it is read (off the main thread, which may still be
        // making the core).
        intent.getStringExtra(com.danvics.hearth.push.Notifications.ID)?.toLongOrNull()?.takeIf { it > 0 }?.let { id ->
            intent.removeExtra(com.danvics.hearth.push.Notifications.ID)
            kotlin.concurrent.thread { com.danvics.hearth.push.Notifications.read(applicationContext, id) }
        }
        intent.getStringExtra(com.danvics.hearth.push.Notifications.LINK)?.takeIf { it.startsWith("/") }?.let { path ->
            intent.removeExtra(com.danvics.hearth.push.Notifications.LINK)
            router.routeOfPath(path)?.let { links.offer(it) }
            return
        }
        com.danvics.hearth.files.OfficeDocs.handedOver(this, intent)?.let { links.offer(LinkRoute.HandedOver(it.toString())); return }
        if (intent.action != Intent.ACTION_VIEW) return
        val data = intent.data ?: return
        val route = router.route(data.toString())
        if (route != null) {
            links.offer(route)
        } else if (data.scheme == "https") {
            // The selector picks a browser (an app for any https address),
            // so the link never comes back to this app.
            val browser = Intent(Intent.ACTION_VIEW, data).addCategory(Intent.CATEGORY_BROWSABLE)
            browser.selector = Intent(Intent.ACTION_VIEW, android.net.Uri.parse("https://")).addCategory(Intent.CATEGORY_BROWSABLE)
            try {
                startActivity(browser)
            } catch (e: android.content.ActivityNotFoundException) {
                // No browser on the device: the link stays unopened.
            }
        }
    }

    /** The app in front: transfers an ended run left go on (the worker
     *  ends at once when there are none or nobody is signed in). */
    override fun onStart() {
        super.onStart()
        com.danvics.hearth.transfers.Work.resume(this)
    }
}
