package com.danvics.hearth.links

/**
 * A web page's console line as the device's log gets it. The log is read
 * by anything with the device on a cable and goes into bug reports, so a
 * line carries no address past its site: a page's address names a file, a
 * chat or a share (a public link's token is its whole secret).
 */
object WebConsole {
    /** An address in running text: a scheme, "://", then up to a space or a quote. */
    private val ADDRESS = Regex("""([a-zA-Z][a-zA-Z0-9+.-]*://[^/\s"'?#]*)[^\s"']*""")

    /** A script's file name: the end of an address that is a .js or .mjs file. */
    private val SCRIPT = Regex("""/([^/?#]+\.m?js)(?:[?#].*)?$""")

    /**
     * The line for [message], said at [line] of [source] (the address of
     * the script, or of the page for a script written in it). Every
     * address in the message is cut to its site; of the source only a
     * script's file name stays.
     */
    fun line(message: String?, source: String?, line: Int): String {
        val text = ADDRESS.replace(message.orEmpty()) { it.groupValues[1] }
        val script = source?.let { SCRIPT.find(it)?.groupValues?.get(1) } ?: return text
        return "$text ($script:$line)"
    }
}
