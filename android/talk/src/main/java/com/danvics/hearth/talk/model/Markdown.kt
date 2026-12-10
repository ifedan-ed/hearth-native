package com.danvics.hearth.talk.model

import com.danvics.hearth.core.TalkMdAlign
import com.danvics.hearth.core.TalkMdKind
import com.danvics.hearth.core.TalkMdSpan
import com.danvics.hearth.core.talkMarkdown
import com.danvics.hearth.core.talkPlainText

/**
 * A message's words as the bubble draws them: blocks of styled runs
 * (paragraphs, headings, list items, quotes, code, rules, tables), each
 * run plain words or a link. The core reads the Markdown and finds the
 * links (talk_markdown: one set of rules for both apps, the web's own,
 * Hearth's docs/talk-markdown.md), so nothing here reads a mark or an
 * address.
 */

/** A run of a message's words with one style; [link] when it is one. A
 *  line break in [text] is a line break drawn; [code] is inline code. */
data class MdSpan(
    val text: String,
    val bold: Boolean = false,
    val italic: Boolean = false,
    val code: Boolean = false,
    val strike: Boolean = false,
    val link: Link? = null,
)

/** How a table's column is aligned. */
enum class MdAlign { Start, Left, Center, Right }

/** What a block of a message is. */
sealed interface MdKind {
    data object Paragraph : MdKind
    /** A heading, [level] 1 to 6. */
    data class Heading(val level: Int) : MdKind
    /** A list item's first block: its [number] in a numbered list, its
     *  box ([checked] or not) when it is a task. */
    data class Item(val number: Long?, val checked: Boolean?) : MdKind
    /** A code block: its text as typed, in one span. */
    data object Code : MdKind
    data object Rule : MdKind
    /** A table: [MdBlock.rows], the header first. */
    data object Table : MdKind
}

/**
 * One block of a message's words. [depth]: how deep in lists it sits (0:
 * not in a list); [quote]: how many quotes it is inside; [rows]: a
 * table's rows, each row's cells, each cell's spans; [aligns]: its
 * columns' alignment.
 */
data class MdBlock(
    val kind: MdKind = MdKind.Paragraph,
    val spans: List<MdSpan> = emptyList(),
    val depth: Int = 0,
    val quote: Int = 0,
    val rows: List<List<List<MdSpan>>> = emptyList(),
    val aligns: List<MdAlign> = emptyList(),
) {
    /** The block's text as typed (a code block's, for Copy code). */
    val text: String get() = spans.joinToString("") { it.text }

    /** The block ends in words: the time stands at the end of its last line. */
    val endsInWords: Boolean get() = kind is MdKind.Paragraph || kind is MdKind.Item || kind is MdKind.Heading
}

/** [text] as the blocks to draw (the core's reader). */
fun markdownBlocks(text: String): List<MdBlock> = talkMarkdown(text).map { b ->
    MdBlock(
        kind = when (val k = b.kind) {
            is TalkMdKind.Paragraph -> MdKind.Paragraph
            is TalkMdKind.Heading -> MdKind.Heading(k.level.toInt())
            is TalkMdKind.Item -> MdKind.Item(k.number?.toLong(), k.checked)
            is TalkMdKind.Code -> MdKind.Code
            is TalkMdKind.Rule -> MdKind.Rule
            is TalkMdKind.Table -> MdKind.Table
        },
        spans = b.spans.map(::span),
        depth = b.depth.toInt(),
        quote = b.quote.toInt(),
        rows = b.rows.map { row -> row.cells.map { cell -> cell.spans.map(::span) } },
        aligns = b.aligns.map {
            when (it) {
                TalkMdAlign.START -> MdAlign.Start
                TalkMdAlign.LEFT -> MdAlign.Left
                TalkMdAlign.CENTER -> MdAlign.Center
                TalkMdAlign.RIGHT -> MdAlign.Right
            }
        },
    )
}

/** Words that are not a person's (a kind's name): one plain paragraph. */
fun plainBlocks(text: String): List<MdBlock> = listOf(MdBlock(spans = listOf(MdSpan(text))))

/** [text] without its Markdown marks, on one line: a quote's, a pinned
 *  message's or a preview's words (the core's rule, the web's own). */
fun plainText(text: String): String = talkPlainText(text)

private fun span(s: TalkMdSpan) = MdSpan(s.text, s.bold, s.italic, s.code, s.strike, s.address?.let { Link(it, s.copy, s.text) })
