package com.danvics.hearth.talk.attach

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/**
 * The attach sheet's strip of recent photos: which are chosen, in the
 * order they were tapped (the number on each check), so they are sent in
 * that order. The photos themselves come from the platform (MediaStore,
 * or the samples in the test builds) as opaque ids (content URIs).
 */
class AttachModel(recent: List<String>) {
    private val state = MutableStateFlow(AttachUi(recent))
    val ui: StateFlow<AttachUi> = state.asStateFlow()

    /** The device's newest photos arrived. */
    fun setRecent(recent: List<String>) = state.update { s -> AttachUi(recent, s.chosen.filter { it in recent }) }

    /** Chooses [photo], or lets it go when chosen. */
    fun toggle(photo: String) = state.update { s ->
        s.copy(chosen = if (photo in s.chosen) s.chosen - photo else s.chosen + photo)
    }

    /** What to send, in order, and the sheet starts empty again. */
    fun take(): List<String> {
        val chosen = state.value.chosen
        state.update { it.copy(chosen = emptyList()) }
        return chosen
    }
}

/** The strip ([recent], newest first) and the chosen photos in order. */
data class AttachUi(val recent: List<String>, val chosen: List<String> = emptyList()) {
    /** The number shown on [photo]'s check (1 is the first chosen), or 0. */
    fun number(photo: String): Int = chosen.indexOf(photo) + 1
}
