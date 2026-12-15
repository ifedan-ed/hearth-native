package com.danvics.hearth.talk.model

/**
 * A link in a message: the [address] it opens (`https://` put before a
 * `www.` address; a path of Hearth's own starts with `/`), what "Copy
 * link" copies ([copy]: the address; a mailbox or number alone), and the
 * link as drawn ([shown]: its words; a long bare address shortened in its
 * middle).
 */
data class Link(val address: String, val copy: String, val shown: String)

/** The words a person wrote, in which marks and links are read: a text
 *  message's, or a photo's, video's or file's caption. */
val Body.words: String?
    get() = when (this) {
        is Body.Text -> text
        is Body.Photo -> caption.ifEmpty { null }
        is Body.Video -> caption.ifEmpty { null }
        is Body.File -> caption.ifEmpty { null }
        else -> null
    }
