package com.danvics.hearth.talk.model

/**
 * A link in a message: the [address] it opens (`https://` put before a
 * `www.` address), what "Copy link" copies ([copy]: the address; a mailbox
 * or number alone), and the link as drawn ([shown]: as written, a long one
 * shortened in its middle).
 */
data class Link(val address: String, val copy: String, val shown: String)

/** A run of a message's words: plain text, or a [link]. */
data class TextPart(val text: String, val link: Link?)

/**
 * [text] as its runs. The core finds the links (talk_text_parts: one set
 * of rules for both apps and the web's), so nothing here reads an address.
 */
fun textParts(text: String): List<TextPart> = com.danvics.hearth.core.talkTextParts(text).map { p ->
    TextPart(p.text, p.address?.let { Link(it, p.copy, p.text) })
}

/** The words a person wrote, in which links are found: a text message's,
 *  or a photo's, video's or file's caption. */
val Body.words: String?
    get() = when (this) {
        is Body.Text -> text
        is Body.Photo -> caption.ifEmpty { null }
        is Body.Video -> caption.ifEmpty { null }
        is Body.File -> caption.ifEmpty { null }
        else -> null
    }
