package com.danvics.hearth.talk.chat

import com.danvics.hearth.talk.model.Comic
import com.danvics.hearth.talk.model.GifItem
import com.danvics.hearth.talk.model.PickerSticker
import com.danvics.hearth.talk.model.StickerPicker
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.said
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The picker's tabs, in their order. */
enum class PickerTab { Stickers, Gifs, Xkcd }

/** `/xkcd` and what follows it in the composer: the words to look for, or
 *  null when the draft is something else (the web's form). */
object SlashXkcd {
    fun query(draft: String): String? {
        val t = draft.trim()
        if (!t.lowercase().startsWith("/xkcd")) return null
        val rest = t.substring(5)
        if (rest.isNotEmpty() && !rest.first().isWhitespace()) return null
        return rest.trim()
    }
}

/** The picker's state: the tab, the words, the packs once read, what the
 *  tab's search found, and a send under way. */
data class PickerUi(
    val tab: PickerTab = PickerTab.Stickers,
    val query: String = "",
    val picker: StickerPicker? = null,
    /** The stickers the search found (null: nothing typed, the packs show). */
    val found: List<PickerSticker>? = null,
    val gifs: List<GifItem>? = null,
    /** GIPHY's stickers rather than its GIFs. */
    val gifStickers: Boolean = false,
    val comics: List<Comic> = emptyList(),
    val busy: Boolean = false,
    val error: String? = null,
) {
    /** The tabs offered: GIFs only while the admins have them on. */
    val tabs: List<PickerTab> get() = PickerTab.entries.filter { it != PickerTab.Gifs || picker?.gifs == true }
}

/**
 * The composer's picker sheet (the web's "GIFs and stickers"): Stickers
 * searched on the device, GIPHY and xkcd asked after a pause in typing
 * (the web's 300 ms). What is sent goes through Talk, sealed like any
 * message in an Encrypted chat.
 */
class PickerModel(
    private val talk: TalkService,
    private val roomId: Long,
    private val scope: CoroutineScope,
    tab: PickerTab = PickerTab.Stickers,
    query: String = "",
    private val pauseMs: Long = 300,
    /** The chat's [ChatModel.reconnects]. */
    private val reconnects: StateFlow<Long> = MutableStateFlow(0L),
) {
    private val state = MutableStateFlow(PickerUi(tab = tab, query = query))
    val ui: StateFlow<PickerUi> = state.asStateFlow()
    private var searching: Job? = null

    /** The sheet opened: the packs read, the tab's first search made. */
    suspend fun load() {
        runCatching { talk.stickerPicker() }
            .onSuccess { p -> state.update { it.copy(picker = p, tab = if (it.tab == PickerTab.Gifs && !p.gifs) PickerTab.Stickers else it.tab) } }
            .onFailure { e -> state.update { it.copy(error = e.said()) } }
        search()
        searching?.join()
    }

    fun tab(t: PickerTab) {
        state.update { it.copy(tab = t) }
        search()
    }

    fun query(q: String) {
        state.update { it.copy(query = q) }
        search()
    }

    fun gifStickers(on: Boolean) {
        state.update { it.copy(gifStickers = on) }
        search()
    }

    /** Waits for the search under way (tests). */
    suspend fun settled() {
        searching?.join()
    }

    private fun search() {
        searching?.cancel()
        val s = state.value
        val q = s.query.trim()
        when (s.tab) {
            PickerTab.Stickers -> state.update { it.copy(found = if (q.isEmpty()) null else talk.searchStickers(s.picker?.packs.orEmpty(), q)) }
            PickerTab.Gifs -> if (s.picker?.gifs == true) {
                searching = scope.launch {
                    if (q.isNotEmpty()) delay(pauseMs)
                    runCatching { talk.gifSearch(s.gifStickers, q) }
                        .onSuccess { g -> state.update { it.copy(gifs = g, error = null) } }
                        .onFailure { e -> if (e !is kotlinx.coroutines.CancellationException) state.update { it.copy(error = e.said()) } }
                }
            }
            PickerTab.Xkcd -> {
                if (q.isEmpty()) {
                    state.update { it.copy(comics = emptyList()) }
                    return
                }
                searching = scope.launch {
                    delay(pauseMs)
                    val got = runCatching { talk.xkcd(q) }.getOrDefault(emptyList())
                    state.update { it.copy(comics = got) }
                }
            }
        }
    }

    /** A sticker's picture as a file (the picker's still, or its moving
     *  one), asked for until it is here ([PictureRetry.file]). */
    suspend fun picture(s: PickerSticker, still: Boolean, shown: suspend () -> Unit = {}): String? =
        PictureRetry.file(reconnects, shown) { talk.stickerPicture(s, still) }

    /** A GIF of GIPHY's as a file, asked for the same way. */
    suspend fun gifPicture(url: String, shown: suspend () -> Unit = {}): String? =
        PictureRetry.file(reconnects, shown) { talk.gifPicture(url) }

    /** Sends; true when it went (the sheet closes). */
    suspend fun send(sticker: PickerSticker) = sending { talk.sendSticker(roomId, sticker) }
    suspend fun send(gif: GifItem) = sending { talk.sendGif(roomId, gif) }
    suspend fun send(comic: Comic) = sending { talk.sendXkcd(roomId, comic) }

    private suspend fun sending(work: suspend () -> Unit): Boolean {
        if (state.value.busy) return false
        state.update { it.copy(busy = true) }
        return try {
            work()
            true
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            state.update { it.copy(error = e.said()) }
            false
        } finally {
            state.update { it.copy(busy = false) }
        }
    }
}
