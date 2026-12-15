package com.danvics.hearth.talk.samples

import com.danvics.hearth.talk.chat.VoiceRecognizer
import kotlinx.coroutines.delay

/** The test builds' sample chats: fixed words, so Transcribe and its
 *  setting can be seen on emulators, which recognise nothing on device. */
class SampleRecognizer : VoiceRecognizer {
    override val available = true
    override suspend fun words(file: String): String {
        delay(400)
        return "Running ten minutes late, save me a seat on the train!"
    }
}
