package com.danvics.hearth.talk

import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.platform.OnDeviceSpeech
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * The web's voice notes as Chromium records them (MediaRecorder, the
 * types the Talk web asks for: MP4 when the browser has it, else WebM;
 * Chromium uses one codec for both), three seconds of its test tone, decoded
 * here as a transcript needs them. The files were recorded by Chromium
 * 1.65's Playwright build (2026-12-17); a note the platform cannot decode
 * gets no words, which this tells apart from no speech.
 */
@RunWith(AndroidJUnit4::class)
class WebVoiceNoteDecodeTest {
    private val test = InstrumentationRegistry.getInstrumentation()
    private val dir = test.targetContext.cacheDir

    private fun decoded(asset: String): Result<Double> = runCatching {
        val src = File(dir, asset).also { f -> test.context.assets.open(asset).use { it.copyTo(f.outputStream()) } }
        val pcm = File(dir, "$asset.pcm")
        try {
            OnDeviceSpeech.decodeToPcm(src, pcm)
            pcm.length() / 2.0 / OnDeviceSpeech.RATE
        } finally {
            src.delete()
            pcm.delete()
        }
    }

    @Test
    fun the_webs_voice_notes_decode() {
        val results = listOf("web-voice-chromium.m4a", "web-voice-chromium.webm").associateWith { decoded(it) }
        results.forEach { (name, r) -> Log.i("WebVoiceNote", "$name: ${r.fold({ "%.2f s".format(it) }, { "failed: $it" })}") }
        results.forEach { (name, r) ->
            val seconds = r.getOrNull()
            assertTrue("$name: ${r.exceptionOrNull() ?: "$seconds s"}", seconds != null && seconds in 2.0..4.0)
        }
    }
}
