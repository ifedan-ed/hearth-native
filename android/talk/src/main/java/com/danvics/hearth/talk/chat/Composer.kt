package com.danvics.hearth.talk.chat

import com.danvics.hearth.core.TalkFormat
import com.danvics.hearth.core.talkFormatDraft
import com.danvics.hearth.core.talkPastedMarkdown

/** A mark of the selection menu's Format (as Telegram's), in its order. */
enum class DraftMark { Bold, Italic, Strikethrough, Monospace, Link, Quote }

/**
 * The draft as the core edits it (compose.rs, which the iPhone's composer
 * calls too): a mark put in at the selection, in UTF-16 units as the
 * field counts, and formatted text pasted from another app written as
 * Markdown.
 */
object Drafts {
    /** [mark] over [start]..[end] of [text]: the new text and selection. */
    fun apply(mark: DraftMark, text: String, start: Int, end: Int): Pair<String, Pair<Int, Int>> {
        val m = when (mark) {
            DraftMark.Bold -> TalkFormat.BOLD
            DraftMark.Italic -> TalkFormat.ITALIC
            DraftMark.Strikethrough -> TalkFormat.STRIKE
            DraftMark.Monospace -> TalkFormat.CODE
            DraftMark.Link -> TalkFormat.LINK
            DraftMark.Quote -> TalkFormat.QUOTE
        }
        val d = talkFormatDraft(text, start.coerceAtLeast(0).toUInt(), end.coerceAtLeast(0).toUInt(), m)
        return d.text to (d.start.toInt() to d.end.toInt())
    }

    /** What another app copied as Markdown, or null when it holds no
     *  formatting (the text is pasted as it is). */
    fun pasted(text: String, html: String): String? = talkPastedMarkdown(text, html)

    /** The draft's first https link as typed (the core finds the same). */
    fun firstLink(text: String): String? =
        text.split(Regex("[\\s<>\"()]+")).firstOrNull { it.length > 8 && it.startsWith("https://", ignoreCase = true) }
            ?.trimEnd('.', ',', ';', ':', '!', '?', '\'')
}

/**
 * Where a held microphone's finger went: up far enough locks the
 * recording (it goes on with the finger lifted, under a panel of its
 * own), left far enough throws it away when let go; otherwise letting go
 * sends.
 */
enum class VoiceSlide {
    Holding, Locked, Discarding;

    companion object {
        /** Up, in dp, for the lock. */
        const val LOCK_DP = 70f
        /** Left, in dp, to throw it away. */
        const val DISCARD_DP = 80f

        /** The slide for a finger moved by [dx], [dy] dp from where it
         *  pressed (up and left negative). Up wins once past the mark. */
        fun of(dx: Float, dy: Float): VoiceSlide = when {
            -dy >= LOCK_DP -> Locked
            -dx >= DISCARD_DP -> Discarding
            else -> Holding
        }
    }
}

/** The device's own speech recognition: nothing of a voice note leaves
 *  the device for its words. */
interface VoiceRecognizer {
    /** The device recognises speech on the device itself (never offered otherwise). */
    val available: Boolean
    /** A voice note's file's words ("" when none were heard). */
    suspend fun words(file: String): String
}
