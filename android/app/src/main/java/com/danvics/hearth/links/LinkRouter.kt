package com.danvics.hearth.links

import java.net.URI
import java.net.URISyntaxException
import java.net.URLDecoder

/** Where an opened Hearth link leads in the app. */
sealed interface LinkRoute {
    /**
     * A place in Files: the person's [path] ("/" the root, "/Docs" a
     * folder, "/Docs/a.pdf" a file, shown selected in its folder).
     */
    data class Files(val path: String) : LinkRoute

    /** A public share link's page ([url], the link as it was opened),
     *  shown in a web view: it needs no account. */
    data class Share(val url: String) : LinkRoute

    /**
     * An area that is not native yet, at [next] (the web app's path and
     * query, "/talk/r/12"): Hearth's web screen, signed in through a
     * one-time web ticket.
     */
    data class Web(val next: String) : LinkRoute

    /** An emailed sign-in link ([url] whole: its address, code and state
     *  are in the fragment, which the core reads). */
    data class SignIn(val url: String) : LinkRoute

    /** New note by the app's intent actions (not a link: AppShortcuts'
     *  NEW_NOTE and QUICK_NOTE); [quick]: a Quick Note. */
    data class NewNote(val quick: Boolean) : LinkRoute

    /** Files' search, ready for typing (not a link: AppShortcuts' SEARCH). */
    data object Search : LinkRoute

    /** The document scanner, into the top folder (not a link:
     *  AppShortcuts' SCAN). */
    data object Scan : LinkRoute

    /** The file at [path], opened as a tap on its row opens it (not a
     *  link: AppShortcuts' OPEN_FILE, the recent files' shortcuts). */
    data class OpenFile(val path: String) : LinkRoute
    /** New task by the app's intent action (TaskShortcuts' NEW_TASK):
     *  Tasks' Inbox with quick add ready. */
    data object NewTask : LinkRoute

    /**
     * A Talk link, at [next] ("/talk/r/12"): Talk is an app of its own,
     * Hearth Talk (Maintainer, 2026-12-03), never a screen of this one; the
     * link is handed to it, or "Get Hearth Talk" is offered.
     */
    data class Talk(val next: String) : LinkRoute

    /** An office document another app opened or shared with Hearth
     *  ([uri], readable by this app): it goes into a folder the person
     *  picks, then opens in Office (files/Office.kt). */
    data class HandedOver(val uri: String) : LinkRoute
}

/**
 * Reads a link to this Hearth ([origin], the app's own: the built-in
 * address, or the stand-in's in a test build) into a [LinkRoute]: the
 * web app's own URLs (Hearth web/src: screens/files/paths.ts routeOf and
 * pathOf, the share pages /s/<token>, the areas' routes), so a link copied
 * from the browser opens the same place in the app. The paths are the
 * manifest's App Links paths; Hearth's assetlinks.json names the app.
 *
 *   /files/all/<path...>      that folder or file, native
 *   /files/library, /reader   the reader (the web's /reader moved to
 *                             /files/library): its web screen
 *   /files, /files/<view>     Files at the root (Recent, Favourites and the
 *                             other views are not native yet)
 *   /talk...                  Hearth Talk's (an app of its own), path and
 *                             query kept (/talk/r/<id>)
 *   /calendar...              its web screen, path and query kept;
 *                             /mail... is the browser's (Mail is the
 *                             phone's own app)
 *   /s/<token>[/...]          the share's public page
 *   /app/signin/...           an emailed sign-in link
 *
 * Anything else (/signin, /connect, /api... stay in the browser), or a
 * link to another host, is not the app's: null.
 */
class LinkRouter(origin: String) {
    private val base = URI(origin)

    /** The route of [link], or null when the app has none for it. */
    fun route(link: String): LinkRoute? {
        val uri = try {
            URI(link)
        } catch (e: URISyntaxException) {
            return null
        }
        if (!sameOrigin(uri)) return null
        val segments = (uri.rawPath ?: "").split('/').filter { it.isNotEmpty() }
        return when (segments.firstOrNull()) {
            "s" -> if (segments.size >= 2) LinkRoute.Share(link) else null
            "files" -> if (segments.getOrNull(1) == LIBRARY) LinkRoute.Web(webNext(uri)) else LinkRoute.Files(filesPath(segments.drop(1)))
            "reader" -> LinkRoute.Web("/files/$LIBRARY")
            // Mail is the phone's own app (2026-12-01): /mail is the browser's.
            "talk" -> LinkRoute.Talk(webNext(uri))
            "calendar" -> LinkRoute.Web(webNext(uri))
            "app" -> if (segments.getOrNull(1) == "signin") LinkRoute.SignIn(link) else null
            else -> null
        }
    }

    /** The web app's path and query, as the link has them (still encoded). */
    private fun webNext(u: URI): String = u.rawPath + (u.rawQuery?.let { "?$it" } ?: "")

    /** The person's path for the segments after /files. */
    private fun filesPath(rest: List<String>): String {
        if (rest.firstOrNull() != ALL) return ROOT
        // "." and ".." are no names in a person's tree (the web's paths never
        // carry them): left out rather than followed.
        val parts = rest.drop(1).map(::decode).filter { it != "." && it != ".." }
        return if (parts.isEmpty()) ROOT else "/" + parts.joinToString("/")
    }

    /** Scheme, host and port as the app's Hearth has them (a missing
     *  port is the scheme's default). */
    private fun sameOrigin(u: URI): Boolean {
        val scheme = u.scheme ?: return false
        val host = u.host ?: return false
        return scheme.equals(base.scheme, ignoreCase = true) && host.equals(base.host, ignoreCase = true) && port(u) == port(base)
    }

    private fun port(u: URI): Int = if (u.port != -1) u.port else if (u.scheme.equals("https", ignoreCase = true)) 443 else 80

    /** One path segment's percent-encoding read back; "+" stays a plus
     *  (a path is not a form), and a broken escape stays as typed, as the
     *  web's pathOf does. */
    private fun decode(segment: String): String = try {
        URLDecoder.decode(segment.replace("+", "%2B"), "UTF-8")
    } catch (e: IllegalArgumentException) {
        segment
    }

    private companion object {
        const val ROOT = "/"
        const val ALL = "all"
        const val LIBRARY = "library"
    }
}
