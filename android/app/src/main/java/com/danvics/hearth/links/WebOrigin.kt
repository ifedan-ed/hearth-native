package com.danvics.hearth.links

import java.net.URI

/** Where a web view's navigation goes. */
enum class WebStep {
    /** A page of this Hearth: it loads in the view. */
    STAY,

    /** An address elsewhere that the system has apps for (a web page, a
     *  mail address, a phone number): handed to the system. */
    SYSTEM,

    /** Anything else (file:, content:, intent:, an app's own scheme):
     *  not followed. A page has no business sending the app there, and
     *  the system refuses some of them by ending the app. */
    NOWHERE,
}

/**
 * Hearth's origin, as the signed-in web views and the link router hold
 * addresses to it: the scheme, the host and the port together. The host
 * alone is not Hearth: an http page or another port on the same machine
 * is another site, and must not load in a view that carries the session.
 */
class WebOrigin(origin: String) {
    private val scheme: String
    private val host: String
    private val port: Int

    init {
        val u = URI(origin)
        scheme = u.scheme.orEmpty().lowercase()
        host = u.host.orEmpty().lowercase()
        port = port(scheme, u.port)
    }

    /** Whether an address of these parts is on this Hearth ([port] -1:
     *  none written, the scheme's own). */
    fun holds(scheme: String?, host: String?, port: Int): Boolean {
        val s = scheme?.lowercase() ?: return false
        val h = host?.lowercase() ?: return false
        return this.host.isNotEmpty() && s == this.scheme && h == this.host && port(s, port) == this.port
    }

    /** Where a view goes for an address of these parts. */
    fun step(scheme: String?, host: String?, port: Int): WebStep = when {
        holds(scheme, host, port) -> WebStep.STAY
        scheme?.lowercase() in SYSTEM -> WebStep.SYSTEM
        else -> WebStep.NOWHERE
    }

    private fun port(scheme: String, port: Int): Int = if (port != -1) port else if (scheme == "https") 443 else 80

    private companion object {
        /** The schemes handed to the system. */
        val SYSTEM = setOf("http", "https", "mailto", "tel")
    }
}
