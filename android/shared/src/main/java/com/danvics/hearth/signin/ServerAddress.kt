package com.danvics.hearth.signin

import android.content.Context
import java.net.URI

/**
 * The Hearth server the app talks to, as the Server field takes it
 * (Maintainer, 2026-11-30: "C", the store's app serves anyone who hosts
 * Hearth; then "No address in Hearth, empty. Let me and they input.").
 * The field starts empty; the last server used is offered after. What is
 * typed becomes an origin (scheme, host, port; https unless http is
 * typed), is checked to be a Hearth ([ServerCheck]), and keeps its own
 * data folder, so two servers' caches never mix.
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

/** The server typed in the Server field, the last one used, kept on the
 *  device; none until one is typed. Read by everything that makes the core. */
object ServerChoice {
    private const val PREFS = "server"
    private const val KEY = "origin"

    fun chosen(context: Context): String? =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null)

    /** Keeps [origin]; the activity is then made again over it. */
    fun choose(context: Context, origin: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, origin).commit()
    }
}

/**
 * Whether an address is a Hearth: its native apps' information
 * (GET /api/v1/apps/native, which every Hearth answers without signing in
 * with the API version and the builds it takes), asked before the
 * address is kept. Blocking: called off the main thread.
 */
object ServerCheck {
    enum class Answer { HEARTH, NOT_HEARTH, UNREACHABLE }

    // Hearth's answer's two fields, read without a JSON library (the
    // check is tested on the JVM, where Android's org.json is a stub).
    private val api = Regex(""""api"\s*:\s*\d""")
    private val minBuild = Regex(""""minBuild"\s*:\s*\{""")

    internal fun isHearthsAnswer(body: String): Boolean = api.containsMatchIn(body) && minBuild.containsMatchIn(body)

    // The answer's "signup": accounts can be created from the sign-in page.
    private val signup = Regex(""""signup"\s*:\s*true""")

    /** Whether Hearth's [body] says sign-ups are on. Public, not internal:
     *  its tests are the app module's (this module has none of its own). */
    fun signupInAnswer(body: String): Boolean = signup.containsMatchIn(body)

    // The answer's "webSignin" ({"passkeys": true, "sso": "Name"}), which
    // holds no braces of its own.
    private val webSignin = Regex(""""webSignin"\s*:\s*\{((?:[^"}]|"(?:[^"\\]|\\.)*")*)\}""")
    private val passkeys = Regex(""""passkeys"\s*:\s*true""")
    private val sso = Regex(""""sso"\s*:\s*"((?:[^"\\]|\\.)*)"""")

    /** What Hearth's [body] says its own sign-in page offers the apps; null
     *  when it has none (a server from before it). */
    fun webSignInInAnswer(body: String): WebSignIn? {
        val inside = webSignin.find(body)?.groupValues?.get(1) ?: return null
        return WebSignIn(passkeys.containsMatchIn(inside), sso.find(inside)?.groupValues?.get(1)?.let(::unescaped)?.takeIf { it.isNotBlank() })
    }

    /** A JSON string's text. */
    private fun unescaped(s: String): String = Regex("""\\(u[0-9a-fA-F]{4}|.)""").replace(s) { m ->
        val e = m.groupValues[1]
        when {
            e.length == 5 -> e.substring(1).toInt(16).toChar().toString()
            e == "n" || e == "t" || e == "r" -> " "
            else -> e
        }
    }

    /** What the sign-in screen offers on a server beyond a password. */
    data class Offers(val signup: Boolean, val web: WebSignIn?)

    /**
     * What the Hearth at [origin] offers: accounts created from its sign-in
     * page (the sign-in then links to [createAccount]) and signing in on
     * that page. Nothing when it cannot be asked. Blocking: called off the
     * main thread.
     */
    fun offers(origin: String): Offers = try {
        val connection = java.net.URI("$origin/api/v1/apps/native").toURL().openConnection() as java.net.HttpURLConnection
        try {
            connection.connectTimeout = 15_000
            connection.readTimeout = 15_000
            if (connection.responseCode != 200) {
                Offers(false, null)
            } else {
                val body = connection.inputStream.use { it.readBytes().decodeToString() }
                Offers(signupInAnswer(body), webSignInInAnswer(body))
            }
        } finally {
            connection.disconnect()
        }
    } catch (e: Exception) {
        Offers(false, null)
    }

    /** The web page that creates an account on the Hearth at [origin]. */
    fun createAccount(origin: String): String = "$origin/?signup"

    fun check(origin: String): Answer {
        val connection = try {
            java.net.URI("$origin/api/v1/apps/native").toURL().openConnection() as java.net.HttpURLConnection
        } catch (e: Exception) {
            return Answer.NOT_HEARTH
        }
        return try {
            connection.connectTimeout = 15_000
            connection.readTimeout = 15_000
            if (connection.responseCode != 200) return Answer.NOT_HEARTH
            val body = connection.inputStream.use { it.readBytes().decodeToString() }
            if (isHearthsAnswer(body)) Answer.HEARTH else Answer.NOT_HEARTH
        } catch (e: java.io.IOException) {
            Answer.UNREACHABLE
        } finally {
            connection.disconnect()
        }
    }
}
