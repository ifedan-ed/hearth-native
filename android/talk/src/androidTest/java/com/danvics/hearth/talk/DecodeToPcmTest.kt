package com.danvics.hearth.talk

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.platform.OnDeviceSpeech
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin

/**
 * The voice note decoder (OnDeviceSpeech.decodeToPcm) on a real recording
 * made here: one second of a 440 Hz tone, AAC in MP4 as the apps record,
 * comes back as one second of 16 kHz mono PCM with the tone in it. The
 * decoder reads each sample into memory of its own before handing it on
 * (a decoder failing mid-read had crashed the app, 2026-12-17); this
 * proves the decode itself still whole.
 */
@RunWith(AndroidJUnit4::class)
class DecodeToPcmTest {
    private val dir = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir

    @Test
    fun a_second_of_aac_is_a_second_of_pcm() {
        val m4a = File(dir, "tone.m4a").also { tone(it, 44_100, 1.0) }
        val pcm = File(dir, "tone.pcm")
        try {
            OnDeviceSpeech.decodeToPcm(m4a, pcm)
            val bytes = pcm.readBytes()
            val seconds = bytes.size / 2.0 / OnDeviceSpeech.RATE
            assertTrue("decoded $seconds s", seconds in 0.9..1.2)
            val shorts = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
            var loud = 0
            while (shorts.hasRemaining()) if (abs(shorts.get().toInt()) > 2_000) loud++
            assertTrue("the tone is there ($loud loud samples)", loud > OnDeviceSpeech.RATE / 4)
        } finally {
            m4a.delete()
            pcm.delete()
        }
    }

    /** [seconds] of a 440 Hz tone at [rate], encoded AAC into [dest] (MP4). */
    private fun tone(dest: File, rate: Int, seconds: Double) {
        val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, rate, 1).apply {
            setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
            setInteger(MediaFormat.KEY_BIT_RATE, 64_000)
        }
        val enc = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
        enc.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        enc.start()
        val mux = MediaMuxer(dest.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
        val total = (rate * seconds).toInt()
        var fed = 0
        var track = -1
        var inputDone = false
        val info = MediaCodec.BufferInfo()
        while (true) {
            if (!inputDone) {
                val i = enc.dequeueInputBuffer(10_000)
                if (i >= 0) {
                    val buf = enc.getInputBuffer(i)!!.order(ByteOrder.LITTLE_ENDIAN)
                    val n = minOf(buf.remaining() / 2, total - fed, 1024)
                    for (k in 0 until n) buf.putShort((sin(2 * PI * 440 * (fed + k) / rate) * 12_000).toInt().toShort())
                    val us = fed * 1_000_000L / rate
                    fed += n
                    inputDone = fed >= total
                    enc.queueInputBuffer(i, 0, n * 2, us, if (inputDone) MediaCodec.BUFFER_FLAG_END_OF_STREAM else 0)
                }
            }
            val o = enc.dequeueOutputBuffer(info, 10_000)
            when {
                o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    track = mux.addTrack(enc.outputFormat)
                    mux.start()
                }
                o >= 0 -> {
                    val out = enc.getOutputBuffer(o)!!
                    if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG == 0 && info.size > 0) mux.writeSampleData(track, out, info)
                    enc.releaseOutputBuffer(o, false)
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
                }
            }
        }
        enc.stop()
        enc.release()
        mux.stop()
        mux.release()
    }
}
