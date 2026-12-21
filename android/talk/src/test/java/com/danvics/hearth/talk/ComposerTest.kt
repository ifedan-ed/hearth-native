package com.danvics.hearth.talk

import com.danvics.hearth.platform.OnDeviceSpeech
import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.DraftMark
import com.danvics.hearth.talk.chat.Drafts
import com.danvics.hearth.talk.chat.PickerModel
import com.danvics.hearth.talk.chat.PickerTab
import com.danvics.hearth.talk.chat.SlashXkcd
import com.danvics.hearth.talk.chat.VoiceRecognizer
import com.danvics.hearth.talk.chat.VoiceSlide
import com.danvics.hearth.talk.model.Body
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/**
 * The composer's additions over the sample chats and the core's own
 * functions: the picker's tabs and sends, /xkcd, the Format marks and
 * formatted pastes, link previews, the voice note's slide, voice notes'
 * words, and the PCM resampling transcription uses.
 */
class ComposerTest {
    @get:Rule val main = MainRule()
    private val ada = 2L

    @Test fun the_stickers_tab_lists_packs_searches_and_sends() = runBlocking {
        val talk = Samples.talk()
        val p = PickerModel(talk, ada, kotlinx.coroutines.MainScope(), pauseMs = 0)
        p.load()
        assertEquals(listOf("Sunny days", "Team"), p.ui.value.picker?.packs?.map { it.title })
        assertEquals(listOf(PickerTab.Stickers, PickerTab.Gifs, PickerTab.Xkcd), p.ui.value.tabs)
        p.query("heart")
        assertEquals(listOf(303L), p.ui.value.found?.map { it.stickerId })
        p.query("team")
        assertEquals(listOf(9L), p.ui.value.found?.map { it.stickerId })
        p.query("")
        val wave = p.ui.value.picker!!.packs[0].stickers[1]
        assertTrue(p.send(wave))
        assertTrue(talk.messages(ada, null, 100).last().body is Body.Sticker)
        p.load()
        assertEquals(listOf(302L), p.ui.value.picker?.recent?.map { it.stickerId })
    }

    @Test fun gifs_and_comics_are_searched_and_sent() = runBlocking {
        val talk = Samples.talk()
        val p = PickerModel(talk, ada, kotlinx.coroutines.MainScope(), PickerTab.Gifs, pauseMs = 0)
        p.load()
        assertEquals(2, p.ui.value.gifs?.size)
        p.query("ball")
        p.settled()
        assertEquals(listOf("sample-ball"), p.ui.value.gifs?.map { it.id })
        assertTrue(p.send(p.ui.value.gifs!![0]))
        assertEquals(Body.Gif("https://media.giphy.com/media/sample-ball/200.webp", 270, 200, "Bouncing ball"), talk.messages(ada, null, 100).last().body)
        p.tab(PickerTab.Xkcd)
        p.query("2")
        p.settled()
        assertEquals(listOf(2L), p.ui.value.comics.map { it.num })
        assertTrue(p.send(p.ui.value.comics[0]))
        assertTrue(talk.messages(ada, null, 100).last().body is Body.Xkcd)
    }

    @Test fun slash_xkcd_opens_the_comics() {
        assertEquals("927", SlashXkcd.query("/xkcd 927"))
        assertEquals("standards", SlashXkcd.query("  /XKCD standards "))
        assertEquals("", SlashXkcd.query("/xkcd"))
        assertNull(SlashXkcd.query("/xkcdx"))
        assertNull(SlashXkcd.query("see /xkcd 1"))
    }

    /** A slash command opens directly on the comic. No tab tap or
     *  second edit of the search field should be needed. */
    @Test fun slash_query_loads_on_open_and_sends_the_selected_comic_once() = runBlocking {
        val talk = Samples.talk()
        val before = talk.messages(ada, null, 100)
        val query = requireNotNull(SlashXkcd.query("/xkcd 2"))
        val picker = PickerModel(talk, ada, this, PickerTab.Xkcd, query, pauseMs = 0)
        picker.load()
        assertEquals(PickerTab.Xkcd, picker.ui.value.tab)
        assertEquals("2", picker.ui.value.query)
        val comic = picker.ui.value.comics.single()
        assertEquals(2L, comic.num)
        assertEquals(before, talk.messages(ada, null, 100))
        assertTrue(picker.send(comic))
        val after = talk.messages(ada, null, 100)
        assertEquals(before.size + 1, after.size)
        val sent = after.last().body as Body.Xkcd
        assertEquals(2, sent.num)
        assertEquals(comic.title, sent.title)
        assertEquals(comic.alt, sent.alt)
    }

    @Test fun format_marks_go_into_the_draft_at_the_selection() {
        val m = ChatModel(Samples.talk(), Samples.times, ada)
        m.setDraft("see you at ten")
        val (text, sel) = m.format(DraftMark.Bold, 11, 14)
        assertEquals("see you at **ten**", text)
        assertEquals(13 to 16, sel)
        assertEquals("see you at **ten**", m.ui.value.draft)
        m.format(DraftMark.Bold, sel.first, sel.second)
        assertEquals("pressed again: off", "see you at ten", m.ui.value.draft)
        assertEquals("> see you at ten", m.format(DraftMark.Quote, 0, 0).first)
        assertEquals("~~a~~", Drafts.apply(DraftMark.Strikethrough, "a", 0, 1).first)
    }

    @Test fun formatted_pastes_become_markdown() {
        assertEquals("Meet **at ten**", Drafts.pasted("Meet at ten", "<p>Meet <b>at ten</b></p>"))
        assertNull(Drafts.pasted("plain", ""))
    }

    @Test fun a_link_typed_is_previewed_and_sent_with_its_card() = runBlocking {
        val talk = Samples.talk()
        val m = ChatModel(talk, Samples.times, ada)
        m.previewPauseMs = 0
        m.setDraft("Look at https://en.example.org/wiki/Kinder_Scout")
        m.previewSettled()
        assertEquals("Kinder Scout", m.ui.value.linkPreview?.title)
        m.send()
        val sent = talk.messages(ada, null, 100).last()
        assertEquals("Wikipedia", sent.preview?.site)
        assertNull(m.ui.value.linkPreview)
        // Taken away: the words go alone, and the same link is not previewed again.
        m.setDraft("https://example.com/a")
        m.previewSettled()
        m.dismissPreview()
        m.setDraft("https://example.com/a ok")
        m.previewSettled()
        assertNull(m.ui.value.linkPreview)
        m.send()
        assertNull(talk.messages(ada, null, 100).last().preview)
        m.makesPreviews = false
        m.setDraft("https://example.com/b")
        m.previewSettled()
        assertNull(m.ui.value.linkPreview)
    }

    @Test fun up_locks_left_discards_else_sends() {
        assertEquals(VoiceSlide.Holding, VoiceSlide.of(0f, 0f))
        assertEquals(VoiceSlide.Holding, VoiceSlide.of(-30f, -69f))
        assertEquals(VoiceSlide.Locked, VoiceSlide.of(-30f, -70f))
        assertEquals("up wins", VoiceSlide.Locked, VoiceSlide.of(-100f, -80f))
        assertEquals(VoiceSlide.Discarding, VoiceSlide.of(-80f, -10f))
    }

    private class Words(override val available: Boolean = true) : VoiceRecognizer {
        var heard = 0
        override suspend fun words(file: String): String {
            heard++
            return "  see you at ten \n"
        }
    }

    @Test fun transcribe_shows_the_words_and_keeps_them_on_the_device() = runBlocking {
        val talk = Samples.talk()
        val m = ChatModel(talk, Samples.times, ada)
        val note = talk.messages(ada, null, 100).first { it.body is Body.Voice }
        assertFalse("no recogniser: not offered", m.canTranscribe(note))
        m.recognizer = Words(available = false)
        assertFalse("not on the device: not offered", m.canTranscribe(note))
        val words = Words()
        m.recognizer = words
        assertTrue(m.canTranscribe(note))
        m.transcribe(note)
        assertEquals("see you at ten", m.ui.value.words[note.key])
        assertEquals("kept in the device's cache", "see you at ten", talk.transcript(ada, note.key))
        assertFalse(m.canTranscribe(note))
        // A new model reads the kept words without asking again.
        val again = ChatModel(talk, Samples.times, ada)
        assertEquals("see you at ten", again.ui.value.words[note.key])
        assertEquals(1, words.heard)
    }

    @Test fun resampling_keeps_the_length_and_joins_blocks() {
        val r = OnDeviceSpeech.Resampler(16_000)
        val second = ShortArray(48_000) { (it % 100).toShort() }
        // One second at 48 kHz in two blocks is about 16,000 samples at 16 kHz.
        val out = r.feed(second.copyOfRange(0, 24_000), 48_000).size + r.feed(second.copyOfRange(24_000, 48_000), 48_000).size
        assertTrue("$out bytes", out / 2 in 15_990..16_000)
    }

    @Test fun back_to_back_notes_play_on_until_another_kind() {
        val talk = Samples.talk()
        val grace = ChatModel(talk, Samples.times, 4)
        val notes = talk.messages(4, null, 10)
        assertEquals(listOf("grace-1", "grace-2"), notes.map { it.key })
        assertEquals("grace-2", grace.nextVoice(notes[0])?.key)
        assertNull("the end of the chat", grace.nextVoice(notes[1]))
        val adaChat = ChatModel(talk, Samples.times, ada)
        val voice = talk.messages(ada, null, 100).first { it.body is Body.Voice }
        assertNull("a sticker follows: the run stops", adaChat.nextVoice(voice))
        assertFalse(grace.voicePlayed(notes[0]))
        grace.voiceStarted(notes[0])
        assertTrue(grace.voicePlayed(notes[0]))
        assertEquals("grace-1", grace.ui.value.playingVoice)
        assertTrue("kept", ChatModel(talk, Samples.times, 4).voicePlayed(notes[0]))
    }
}
