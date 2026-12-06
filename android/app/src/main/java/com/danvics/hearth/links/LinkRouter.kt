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
    /** New task by the app's intent action (AppShortcuts' NEW_TASK):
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
    /** The Library (/files/library and below it, /reader): the native
     *  shelf (library/LibraryPlace.kt). */
    data object Library : LinkRoute

    /** A file opened in the reader (/reader/<id>, the web's own link to
     *  a book or a PDF in its reader): the native reader. */
    data class Book(val fileId: Long) : LinkRoute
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
 *   /files/library[/...], /reader   the Library, native (the web's
 *                             /reader moved to /files/library)
 *   /reader/<id>              that file in the native reader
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
 * link to another host, is not the app's: null. So is a link whose path
 * has a "." or ".." name or a backslash, however encoded: no page of
 * Hearth's has one, and such a path would name another page to whatever
 * resolved it later (the web ticket's "next").
 */
class LinkRouter(private val origin: String) {
    /** The route of [path], a path on this Hearth (a notification's link). */
    fun routeOfPath(path: String): LinkRoute? = route(origin.trimEnd('/') + path)

    private val base = WebOrigin(origin)

    /** The route of [link], or null when the app has none for it. */
    fun route(link: String): LinkRoute? {
        val uri = try {
            URI(link)
        } catch (e: URISyntaxException) {
            return null
        }
        if (!sameOrigin(uri)) return null
        val segments = (uri.rawPath ?: "").split('/').filter { it.isNotEmpty() }
        if (segments.any { odd(decode(it)) }) return null
        return when (segments.firstOrNull()) {
            "s" -> if (segments.size >= 2) LinkRoute.Share(link) else null
            "files" -> if (segments.getOrNull(1) == LIBRARY) LinkRoute.Library else LinkRoute.Files(filesPath(segments.drop(1)))
            "reader" -> segments.getOrNull(1)?.toLongOrNull()?.takeIf { it > 0 }?.let { LinkRoute.Book(it) } ?: LinkRoute.Library
            // Mail is the phone's own app (2026-12-01): /mail is the browser's.
            "talk" -> LinkRoute.Talk(webNext(segments, uri))
            "calendar" -> LinkRoute.Web(webNext(segments, uri))
            "app" -> if (segments.getOrNull(1) == "signin") LinkRoute.SignIn(link) else null
            else -> null
        }
    }

    /** The web app's path and query, still encoded: the path made again
     *  from its names, so it starts with one slash and has no empty name
     *  ("//host/..." would read as another site's address). */
    private fun webNext(segments: List<String>, u: URI): String =
        "/" + segments.joinToString("/") + (u.rawQuery?.let { "?$it" } ?: "")

    /** A name no path of Hearth's has: one that climbs or stays ("..",
     *  "."), or carries a backslash (a slash to some readers). */
    private fun odd(name: String): Boolean = name == "." || name == ".." || '\\' in name

    /** The person's path for the segments after /files. */
    private fun filesPath(rest: List<String>): String {
        if (rest.firstOrNull() != ALL) return ROOT
        val parts = rest.drop(1).map(::decode)
        return if (parts.isEmpty()) ROOT else "/" + parts.joinToString("/")
    }

    /** Scheme, host and port as the app's Hearth has them (a missing
     *  port is the scheme's default). */
    private fun sameOrigin(u: URI): Boolean = base.holds(u.scheme, u.host, u.port)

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
