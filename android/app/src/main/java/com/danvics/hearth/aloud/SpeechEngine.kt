package com.danvics.hearth.aloud

import android.content.Context
import android.media.AudioAttributes
import android.os.Bundle
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.speech.tts.Voice
import java.util.Locale

/**
 * What read aloud speaks with: the system's voice on a device, a timed
 * stand-in in the emulator's flow (which has no voice data to rely on).
 * One piece at a time: [speak] replaces whatever was being said.
 */
interface SpeechEngine {
    /** The book's language (a BCP 47 tag, or empty: the system's), the
     *  voice chosen (its name, or empty: the system's for the language)
     *  and the speed (1 the voice's own pace). */
    fun configure(language: String, voice: String, speed: Double)

    /** Says [text]; [onDone] once it has been said (on any thread), never
     *  for a piece cut short by [stop] or the next [speak]. */
    fun speak(text: String, onDone: () -> Unit)

    /** Stops speaking at once. */
    fun stop()

    /** Lets the engine go. */
    fun shutdown()
}

/** How read aloud makes its engine: the system's voice, unless a test
 *  set another (the emulator flow's timed one). */
object SpeechEngines {
    @Volatile
    var make: (Context) -> SpeechEngine = { AndroidSpeech(it) }
}

/**
 * The system's text to speech: the engine the person chose in Android's
 * settings, speaking as media (so the media volume and the media session
 * govern it). Speech asked for before the engine is ready waits for it.
 */
class AndroidSpeech(context: Context) : SpeechEngine {
    private val lock = Any()
    private var ready = false

    /** The piece waiting for the engine, and its callback. */
    private var waiting: Pair<String, () -> Unit>? = null
    private var config: Triple<String, String, Double>? = null

    /** The utterance being said, and what to do when it is. */
    private var current: String? = null
    private var done: (() -> Unit)? = null
    private var serial = 0L

    private val tts: TextToSpeech = TextToSpeech(context.applicationContext) { status ->
        val next = synchronized(lock) {
            ready = status == TextToSpeech.SUCCESS
            waiting.also { waiting = null }
        }
        if (status != TextToSpeech.SUCCESS) return@TextToSpeech
        config?.let { (l, v, s) -> apply(l, v, s) }
        next?.let { (t, d) -> speak(t, d) }
    }

    init {
        tts.setAudioAttributes(
            AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build(),
        )
        tts.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(utteranceId: String?) {}

            override fun onDone(utteranceId: String?) {
                val d = synchronized(lock) {
                    if (utteranceId != current) return
                    current = null
                    done.also { done = null }
                }
                d?.invoke()
            }

            @Deprecated("Deprecated in Java")
            override fun onError(utteranceId: String?) = onDone(utteranceId)

            // An engine that cannot say a piece (a character it has no
            // sound for) goes on to the next, as the web's read aloud does.
            override fun onError(utteranceId: String?, errorCode: Int) = onDone(utteranceId)
        })
    }

    override fun configure(language: String, voice: String, speed: Double) {
        config = Triple(language, voice, speed)
        if (synchronized(lock) { ready }) apply(language, voice, speed)
    }

    private fun apply(language: String, voice: String, speed: Double) {
        val locale = if (language.isEmpty()) Locale.getDefault() else Locale.forLanguageTag(language)
        tts.setLanguage(locale)
        // The voice chosen, when it speaks the book's language; else the
        // system's own voice for it.
        if (voice.isNotEmpty()) {
            runCatching { tts.voices }.getOrNull()
                ?.firstOrNull { it.name == voice && it.locale.language == locale.language }
                ?.let { tts.setVoice(it) }
        }
        tts.setSpeechRate(speed.toFloat())
    }

    override fun speak(text: String, onDone: () -> Unit) {
        val id = synchronized(lock) {
            if (!ready) {
                waiting = text to onDone
                return
            }
            serial++
            current = "aloud-$serial"
            done = onDone
            current!!
        }
        tts.speak(text, TextToSpeech.QUEUE_FLUSH, Bundle(), id)
    }

    override fun stop() {
        synchronized(lock) {
            current = null
            done = null
            waiting = null
        }
        tts.stop()
    }

    override fun shutdown() {
        stop()
        tts.shutdown()
    }

    companion object {
        /** The voices installed on the device for [language] (all, when
         *  empty), without those that need a network or are not yet
         *  downloaded, by name. */
        fun voices(tts: TextToSpeech, language: String): List<Voice> =
            runCatching { tts.voices }.getOrNull().orEmpty()
                .filter { v ->
                    !v.isNetworkConnectionRequired &&
                        TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in v.features.orEmpty() &&
                        (language.isEmpty() || v.locale.language == Locale.forLanguageTag(language).language)
                }
                .sortedBy { it.name }

        /** A voice's name for people: its language and region, and the
         *  engine's own short name for it ("English (United States) · sfg"). */
        fun label(v: Voice): String {
            val parts = v.name.split('-', '#', '_')
            val short = parts.getOrNull(3)?.takeIf { parts.getOrNull(2) == "x" } ?: v.name
            return v.locale.displayName + " · " + short
        }
    }
}
