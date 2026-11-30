package com.danvics.hearth.links

/**
 * The bar's title over a Hearth page that moves by itself (the kept
 * Office page, a file's page: the Library opening another book, a link):
 * the page's own title, which Hearth writes as "<name> - Hearth" (with
 * "(3) " before it while mail is unread), read back to the name.
 */
object PageTitle {
    private val unread = Regex("""^\(\d+\+?\) """)

    /** The name in a page's title; null when the page names nothing of
     *  its own (empty, or just "Hearth"), so the bar keeps what it showed. */
    fun shown(title: String?): String? {
        var t = title?.trim() ?: return null
        t = t.replace(unread, "").removeSuffix(" - Hearth").trim()
        return if (t.isEmpty() || t == "Hearth" || t == "- Hearth") null else t
    }
}
