package com.danvics.hearth.talk.platform

import android.content.Context
import com.danvics.hearth.platform.OnDeviceSpeech
import com.danvics.hearth.talk.chat.VoiceRecognizer
import java.io.File

/**
 * Hearth Talk's own settings on this device: link previews (made by this
 * device, on until turned off) and transcribing voice notes by themselves
 * (off until turned on). Kept in the app's preferences, which go with
 * sign-out and a wipe as every setting does.
 */
class TalkSettings(context: Context) {
    private val prefs = context.getSharedPreferences("talk", Context.MODE_PRIVATE)

    var linkPreviews: Boolean
        get() = prefs.getBoolean(PREVIEWS, true)
        set(on) = prefs.edit().putBoolean(PREVIEWS, on).apply()

    var transcribe: Boolean
        get() = prefs.getBoolean(TRANSCRIBE, false)
        set(on) = prefs.edit().putBoolean(TRANSCRIBE, on).apply()

    private companion object {
        const val PREVIEWS = "link_previews"
        const val TRANSCRIBE = "transcribe_voice_notes"
    }
}

/** The phone's own on-device recognition (the shared OnDeviceSpeech, as
 *  Hearth's Quick capture uses), offered only where the phone has it. */
class DeviceRecognizer(private val context: Context) : VoiceRecognizer {
    override val available: Boolean get() = OnDeviceSpeech.available(context)
    override suspend fun words(file: String): String = OnDeviceSpeech.words(context, File(file))
}
