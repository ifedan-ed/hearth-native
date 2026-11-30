package com.danvics.hearth.signin

import android.content.Context
import java.net.URI

/**
 * The Hearth server the app talks to, as the sign-in's Server field takes
 * it (Maintainer, 2026-11-30, "C": the store's app serves anyone who hosts
 * Hearth, with his own Hearth filled in). What is typed becomes an origin
 * (scheme, host, port; https unless http is typed); each server keeps its
 * own data folder, so two servers' caches never mix.
 */
object ServerAddress {
    /** The origin for what was typed ("hearth.example.org",
     *  "https://hearth.example.org/files/"): null when it is no web address. */
    fun origin(typed: String): String? {
        var text = typed.trim()
        if (text.isEmpty() || text.contains(' ')) return null
        if (!text.contains("://")) text = "https://$text"
        val uri = try { URI(text) } catch (e: java.net.URISyntaxException) { return null }
        val scheme = uri.scheme?.lowercase() ?: return null
        if (scheme != "https" && scheme != "http") return null
        val host = uri.host?.lowercase()?.takeIf { it.isNotEmpty() } ?: return null
        if (!host.contains('.') && !host.contains(':') && host != "localhost") return null
        return "$scheme://$host" + (if (uri.port >= 0) ":${uri.port}" else "")
    }

    /** What the field shows for an origin: https:// left out. */
    fun shown(origin: String): String = origin.removePrefix("https://")

    /** The data folder's name for [origin]: the built-in Hearth keeps the
     *  folder it always had ([base]); another server gets one of its own. */
    fun folder(origin: String, builtIn: String, base: String): String {
        if (origin == builtIn) return base
        return base + "-" + shown(origin).map { if (it.isLetterOrDigit() || it == '.' || it == '-') it else '-' }.joinToString("")
    }
}

/** The server chosen in the Server field, kept on the device (none: the
 *  built-in Hearth). Read by every part of the app that makes the core. */
object ServerChoice {
    private const val PREFS = "server"
    private const val KEY = "origin"

    fun chosen(context: Context): String? =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null)

    /** Keeps [origin] (the built-in one as none). */
    fun choose(context: Context, origin: String, builtIn: String) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
        if (origin == builtIn) prefs.remove(KEY) else prefs.putString(KEY, origin)
        prefs.commit()
    }
}
