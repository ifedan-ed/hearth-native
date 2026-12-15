package com.danvics.hearth.platform

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import com.danvics.hearth.core.HearthInterface

/**
 * Tells the core whether the default network is metered (mobile data, a
 * phone's hotspot), for "Only on Wi-Fi": while it is, the downloads that
 * keep files offline wait (the core's Transfers::set_metered). Android's
 * own word is the network's NOT_METERED capability, which a metered Wi-Fi
 * lacks too, so a hotspot counts as metered as the person would expect.
 *
 * Watches for the process's life from the core's creation; [onUnmetered]
 * runs each time the network becomes unmetered, so what waited goes, and
 * a network coming back has the core's live connection try at once.
 */
object Metered {
    fun watch(context: Context, core: HearthInterface, onUnmetered: () -> Unit) {
        val cm = context.getSystemService(ConnectivityManager::class.java) ?: return
        // The answer now, before the first callback: a transfer started at
        // once (the app's first screen) already sees it.
        core.setMetered(cm.activeNetwork?.let(cm::getNetworkCapabilities)?.let(::metered) ?: false)
        cm.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            @Volatile private var last: Boolean? = null

            // A network again: the live connection tries at once.
            override fun onAvailable(network: Network) = core.liveNetworkBack()

            override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                val now = metered(caps)
                if (now == last) return
                last = now
                core.setMetered(now)
                if (!now) onUnmetered()
            }
        })
    }

    private fun metered(caps: NetworkCapabilities) = !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
}
