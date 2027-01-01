package com.danvics.hearth.talk.meet

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow

/** One line of a meeting's chat. */
data class ChatLine(val id: String, val from: String, val name: String, val text: String, val atMs: Long, val mine: Boolean)

/** What of the person's is on once in the call. */
data class MeetingDevices(val microphone: Boolean, val camera: Boolean)

/**
 * A meeting's call as the screen uses it: LiveKit's room with no
 * end-to-end key (Hearth sees and hears a meeting, as its page says), and
 * the meeting's chat over the room's data channel, as the web's
 * (topic hearth.chat; docs/decisions.md, "Talk meetings: the lobby and the
 * chat"). [LiveKitMeeting] is the real one; tests give a stand-in.
 */
interface MeetingMedia {
    suspend fun connect(url: String, token: String, video: Boolean): MeetingDevices
    /** On or off; whether it is on then (the person may not allow it). */
    suspend fun setMicrophone(on: Boolean): Boolean
    suspend fun setCamera(on: Boolean): Boolean
    suspend fun leave()

    /** The call was closed from the other side, or its connection was
     *  given up: no word of a hang-up here. */
    val lost: SharedFlow<Unit>

    /** The chat so far, oldest first. */
    val chat: StateFlow<List<ChatLine>>
    /** Lines not seen while the chat was closed. */
    val unread: StateFlow<Int>
    /** Says something to everyone in the call; false when it could not go. */
    suspend fun say(text: String): Boolean
    /** The chat is open (its lines read) or closed. */
    fun chatSeen(open: Boolean)

    /** Who else is in the call, by name. */
    val people: StateFlow<List<String>>
    @Composable fun Remote(modifier: Modifier)
    @Composable fun Self(modifier: Modifier)
}
