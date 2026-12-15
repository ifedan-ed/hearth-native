package com.danvics.hearth.talk.call

import android.media.AudioManager
import android.media.ToneGenerator

/**
 * The caller's ringback tone: heard while the other side's phone rings,
 * stopped when they answer, decline, the call ends or it rings out
 * ([CallUi.ringing] says when). The system's own supervisory ringtone on
 * the voice call's stream (ToneGenerator), so it plays in the earpiece or
 * the speaker as the call does, and nothing is bundled.
 */
class Ringback {
    private var tone: ToneGenerator? = null

    fun set(ringing: Boolean) {
        if (ringing == (tone != null)) return
        if (ringing) {
            tone = runCatching { ToneGenerator(AudioManager.STREAM_VOICE_CALL, VOLUME) }.getOrNull()?.also {
                it.startTone(ToneGenerator.TONE_SUP_RINGTONE)
            }
        } else {
            tone?.run { stopTone(); release() }
            tone = null
        }
    }

    private companion object {
        /** Of ToneGenerator's 0 to 100. */
        const val VOLUME = 70
    }
}
