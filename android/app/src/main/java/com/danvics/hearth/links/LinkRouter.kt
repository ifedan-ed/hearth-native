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

    /** The file or folder [id] of Files, by its number (/files/id/<id>: a
     *  notification's, a Copilot card's): opened over its folder. */
    data class Item(val id: Long) : LinkRoute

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

    /** The picker of files, or with [photos] of photos and videos,
     *  uploading where New does (not a link: AppShortcuts'
     *  UPLOAD_FILES and UPLOAD_PHOTOS). */
    data class Upload(val photos: Boolean) : LinkRoute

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
 *   /files/id/<id>            that file, native, over its folder (with a
 *                             query or an anchor: the signed-in Files page)
 *   /files/spaces             the signed-in Files page
 *   /files/library[/...], /reader   the Library, native (the web's
 *                             /reader moved to /files/library)
 *   /reader/<id>              that file in the native reader
 *   /files                    Files at the root
 *   /files/<view>             Shared, Recent and the other views: their
 *                             signed-in page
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
    fun routeOfPath(path: String): LinkRoute? = route(address(path), fromApp = true)

    /** The whole address of [path] on this Hearth. */
    fun address(path: String): String = origin.trimEnd('/') + path

    private val base = WebOrigin(origin)

    /** The route of [link]. A link from a notification or a source in
     *  the app can also open the areas in [AREAS] and a Spaces page,
     *  signed in; the OS leaves those to the browser. The same origin and
     *  path checks apply to both. */
    fun route(link: String, fromApp: Boolean = false): LinkRoute? {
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
            "files" -> when (segments.getOrNull(1)) {
                LIBRARY -> LinkRoute.Library
                "spaces" -> if (segments.size == 2) document(segments, uri) else null
                "id" -> when {
                    segments.size != 3 || !validId(segments[2]) -> null
                    uri.rawQuery == null && uri.rawFragment == null -> LinkRoute.Item(segments[2].toLong())
                    else -> document(segments, uri)
                }
                in VIEWS -> document(segments, uri)
                else -> LinkRoute.Files(filesPath(segments.drop(1)))
            }
            "spaces" -> if (fromApp && spaceAddress(segments)) document(segments, uri) else null
            "reader" -> segments.getOrNull(1)?.toLongOrNull()?.takeIf { it > 0 }?.let { LinkRoute.Book(it) } ?: LinkRoute.Library
            // Mail is the phone's own app (2026-12-01): /mail is the browser's.
            "talk" -> LinkRoute.Talk(webNext(segments, uri))
            "calendar" -> LinkRoute.Web(webNext(segments, uri))
            "app" -> if (segments.getOrNull(1) == "signin") LinkRoute.SignIn(link) else null
            "pdf" -> if (fromApp && segments.size == 2 && validId(segments[1])) document(segments, uri) else null
            in AREAS -> if (fromApp) document(segments, uri) else null
            else -> null
        }
    }

    /** The web app's path and query, still encoded: the path made again
     *  from its names, so it starts with one slash and has no empty name
     *  ("//host/..." would read as another site's address). */
    private fun webNext(segments: List<String>, u: URI): String =
        "/" + segments.joinToString("/") + (u.rawQuery?.let { "?$it" } ?: "")

    /** Keep the selected file, review version and any page anchor intact.
     *  Only the library can decide which bytes this person can read. */
    private fun document(segments: List<String>, u: URI) =
        LinkRoute.Web(webNext(segments, u) + (u.rawFragment?.let { "#$it" } ?: ""))

    private fun validId(part: String): Boolean =
        part.all { it in '0'..'9' } && (part.toLongOrNull() ?: 0L) > 0

    /** Spaces itself, its approvals, or one library, list, page or wiki
     *  page under a named space. */
    private fun spaceAddress(parts: List<String>): Boolean =
        parts.size == 1 || parts == listOf("spaces", "approvals") ||
            (parts.size == 4 && parts[2] in SPACE_PARTS && validId(parts[3]) && SLUG.matches(parts[1]))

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

        /** Files' views that are the web's (its modules/files.ts). */
        val VIEWS = setOf("shared", "recent", "favourites", "tags", "activity", "trash")

        /** The areas a notification or a Copilot card may name. */
        val AREAS = setOf(
            "admin", "appointments", "contacts", "deck", "forms", "notes", "references", "settings", "tables", "tasks", "teams",
        )
        val SPACE_PARTS = setOf("libraries", "lists", "pages", "wiki")
        val SLUG = Regex("[a-z0-9]+(-[a-z0-9]+)*")
    }
}
