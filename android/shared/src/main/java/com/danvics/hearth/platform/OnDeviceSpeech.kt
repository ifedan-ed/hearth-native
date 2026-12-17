package com.danvics.hearth.platform

import android.content.Context
import android.content.Intent
import android.media.AudioFormat
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.Build
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.coroutines.resume
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * The system's on-device speech recognition (Android 13 and later, where
 * the phone has an on-device recogniser: its audio-source extras read a
 * file's samples), for Hearth's Quick capture and Hearth Talk's voice
 * notes. Nothing leaves the device. A recording of any kind the platform
 * decodes (AAC in MP4, the web's WebM voice notes, WAV) is decoded here to
 * 16 kHz mono 16-bit PCM, the shape the recogniser reads. Answers the
 * words, or "" where the phone cannot transcribe on the device.
 */
object OnDeviceSpeech {
    /** The rate the recogniser is given. */
    const val RATE = 16_000

    /** The largest compressed audio sample read (a compressed audio frame is a few hundred bytes). */
    private const val SAMPLE_MAX = 256 * 1024

    /** Whether this phone transcribes on the device. */
    @ChecksSdkIntAtLeast(api = Build.VERSION_CODES.TIRAMISU)
    fun available(context: Context): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && SpeechRecognizer.isOnDeviceRecognitionAvailable(context)

    /** [audio]'s words: decoded to PCM beside it, recognised, the PCM removed. */
    suspend fun words(context: Context, audio: File): String {
        if (!available(context)) return ""
        val pcm = File(context.cacheDir, "speech-${System.nanoTime()}.pcm")
        try {
            withContext(Dispatchers.IO) { decodeToPcm(audio, pcm) }
            return withTimeoutOrNull(LIMIT_MS) { recognise(context, pcm) }.orEmpty()
        } finally {
            pcm.delete()
        }
    }

    /**
     * Decodes the first audio track of [src] into [dest] as 16 kHz mono
     * 16-bit little-endian PCM: the platform's decoder, its channels mixed
     * down and its rate brought to 16 kHz by linear interpolation (speech
     * needs no better). A WAV's samples are taken as they are.
     */
    fun decodeToPcm(src: File, dest: File) {
        val ex = MediaExtractor()
        ex.setDataSource(src.path)
        val track = (0 until ex.trackCount).firstOrNull { ex.getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true }
            ?: error("no sound in ${src.name}")
        ex.selectTrack(track)
        val format = ex.getTrackFormat(track)
        if (format.getString(MediaFormat.KEY_MIME) == MediaFormat.MIMETYPE_AUDIO_OPUS) codecHeader(format)
        val codec = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME)!!)
        codec.configure(format, null, null, 0)
        codec.start()
        var rate = format.getInteger(MediaFormat.KEY_SAMPLE_RATE)
        var channels = format.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
        val out = dest.outputStream().buffered()
        val resampler = Resampler(RATE)
        val info = MediaCodec.BufferInfo()
        var inputDone = false
        // The next sample, read from the file into memory of our own before
        // the decoder is asked for a buffer. Read straight into the
        // decoder's buffer, as before, a decoder that failed meanwhile (the
        // decoder of a web voice note, 2026-12-17) had already let that
        // buffer go, and the extractor's copy into it ended the whole app
        // (SIGSEGV in NuMediaExtractor::readSampleData). Copied in Java, a
        // decoder in error throws on dequeue, which ends only this decode;
        // what is left is the moment between getInputBuffer and put.
        val sample = ByteBuffer.allocate(SAMPLE_MAX)
        try {
            while (true) {
                if (!inputDone) {
                    sample.clear()
                    val n = ex.readSampleData(sample, 0)
                    val i = codec.dequeueInputBuffer(10_000)
                    if (i >= 0) {
                        if (n < 0) {
                            codec.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            inputDone = true
                        } else {
                            val dst = codec.getInputBuffer(i) ?: error("the decoder gave no buffer")
                            check(n <= dst.remaining()) { "a sample of $n bytes for a buffer of ${dst.remaining()}" }
                            sample.limit(n)
                            dst.put(sample)
                            codec.queueInputBuffer(i, 0, n, ex.sampleTime, 0)
                            ex.advance()
                        }
                    }
                }
                val o = codec.dequeueOutputBuffer(info, 10_000)
                when {
                    o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                        rate = codec.outputFormat.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                        channels = codec.outputFormat.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
                    }
                    o >= 0 -> {
                        val buf = codec.getOutputBuffer(o)!!.order(ByteOrder.LITTLE_ENDIAN)
                        buf.position(info.offset)
                        buf.limit(info.offset + info.size)
                        val shorts = buf.asShortBuffer()
                        val frames = shorts.remaining() / channels
                        val mono = ShortArray(frames) { f ->
                            var sum = 0
                            for (ch in 0 until channels) sum += shorts.get(f * channels + ch)
                            (sum / channels).toShort()
                        }
                        out.write(resampler.feed(mono, rate))
                        codec.releaseOutputBuffer(o, false)
                        if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
                    }
                }
            }
        } finally {
            out.close()
            codec.stop()
            codec.release()
            ex.release()
        }
    }

    /**
     * The decoder's header (csd-0, an OpusHead, and the pre-skip and seek
     * pre-roll in csd-1 and csd-2) made again from what the file says.
     * The web's voice notes from Chromium are MP4 with this codec, and the
     * platform's MP4 reader hands on a header the platform's own decoder
     * refuses (a header parse error in its log, every note
     * from Chromium, 2026-12-17; the same note in WebM decodes): the
     * fields are read here from either form, an OpusHead or the MP4's
     * dOps (big-endian, version 0), and written as the decoder reads them.
     * A header the decoder already reads is written again the same.
     */
    internal fun codecHeader(format: MediaFormat) {
        val given = format.getByteBuffer("csd-0") ?: return
        val b = ByteArray(given.remaining()).also { given.duplicate().get(it) }
        android.util.Log.d("OnDeviceSpeech", "codec header given: ${b.joinToString("") { "%02x".format(it) }}")
        val head = "OpusHead".toByteArray()
        // Seen from Chromium's MP4: "OpusHead", eleven bytes of zeros and the
        // whole dOps box (its size and name too) after them; its fields are
        // the ones after the name.
        val dops = (0..b.size - 4).firstOrNull { String(b, it, 4, Charsets.ISO_8859_1) == "dOps" }
        val body = when {
            dops != null -> b.copyOfRange(dops + 4, b.size)
            b.size >= 19 && b.copyOfRange(0, 8).contentEquals(head) -> b.copyOfRange(8, b.size)
            else -> b
        }
        if (body.size < 11) return
        val channels = body[1].toInt() and 0xff
        // The pre-skip and rate: little-endian in an OpusHead, big-endian
        // in dOps; whichever reading is plausible (a rate of the codec's,
        // a pre-skip under a second) is the one.
        val le = ByteBuffer.wrap(body).order(ByteOrder.LITTLE_ENDIAN)
        val be = ByteBuffer.wrap(body).order(ByteOrder.BIG_ENDIAN)
        val rates = setOf(8_000, 12_000, 16_000, 24_000, 48_000)
        val bigEndian = le.getInt(4) !in rates && be.getInt(4) in rates
        val src = if (bigEndian) be else le
        val preSkip = src.getShort(2).toInt() and 0xffff
        val rate = src.getInt(4).takeIf { it in rates } ?: 48_000
        val family = if (body.size > 10) body[10].toInt() and 0xff else 0
        if (channels == 0 || preSkip >= 48_000) return
        val out = ByteBuffer.allocate(19 + (if (family != 0) body.size - 11 else 0)).order(ByteOrder.LITTLE_ENDIAN)
        out.put(head).put(1).put(channels.toByte()).putShort(preSkip.toShort()).putInt(rate).putShort(0).put(family.toByte())
        if (family != 0) out.put(body, 11, body.size - 11)
        out.flip()
        format.setByteBuffer("csd-0", out)
        val ns = { v: Long -> ByteBuffer.allocate(8).order(ByteOrder.nativeOrder()).putLong(v).flip() as ByteBuffer }
        format.setByteBuffer("csd-1", ns(preSkip * 1_000_000_000L / 48_000))
        format.setByteBuffer("csd-2", ns(80_000_000L))
    }

    /** Linear resampling to [target] Hz across successive blocks. */
    class Resampler(private val target: Int) {
        private var pos = 0.0
        private var last: Short = 0

        /** [mono] at [rate] Hz as little-endian 16-bit samples at the target rate. */
        fun feed(mono: ShortArray, rate: Int): ByteArray {
            if (mono.isEmpty()) return ByteArray(0)
            val step = rate.toDouble() / target
            val out = ByteBuffer.allocate(((mono.size / step) + 2).toInt() * 2).order(ByteOrder.LITTLE_ENDIAN)
            // Sample -1 is the previous block's last, so the blocks join.
            while (pos < mono.size - 1) {
                val i = kotlin.math.floor(pos).toInt()
                val frac = pos - i
                val a = if (i < 0) last.toInt() else mono[i].toInt()
                val b = mono[i + 1].toInt()
                out.putShort((a + (b - a) * frac).toInt().toShort())
                pos += step
            }
            pos -= mono.size
            last = mono.last()
            return out.array().copyOf(out.position())
        }
    }

    // Reached only through [available]: the audio-source extras are Android 13.
    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    private suspend fun recognise(context: Context, pcm: File): String = withContext(Dispatchers.Main) {
        suspendCancellableCoroutine { done ->
            val words = StringBuilder()
            val source = ParcelFileDescriptor.open(pcm, ParcelFileDescriptor.MODE_READ_ONLY)
            val recogniser = SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
            var ended = false
            fun finish() {
                if (ended) return
                ended = true
                recogniser.destroy()
                source.close()
                if (done.isActive) done.resume(words.toString().trim())
            }
            recogniser.setRecognitionListener(object : RecognitionListener {
                override fun onSegmentResults(segment: Bundle) {
                    segment.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.let { words.append(it).append(' ') }
                }
                override fun onResults(results: Bundle) {
                    results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.let { words.append(it) }
                    finish()
                }
                override fun onEndOfSegmentedSession() = finish()
                override fun onError(error: Int) = finish()
                override fun onReadyForSpeech(params: Bundle?) {}
                override fun onBeginningOfSpeech() {}
                override fun onRmsChanged(rmsdB: Float) {}
                override fun onBufferReceived(buffer: ByteArray?) {}
                override fun onEndOfSpeech() {}
                override fun onPartialResults(partialResults: Bundle?) {}
                override fun onEvent(eventType: Int, params: Bundle?) {}
            })
            val ask = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, source)
                .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT, 1)
                .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING, AudioFormat.ENCODING_PCM_16BIT)
                .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, RATE)
                // The whole recording, pause after pause, not only its
                // first sentence.
                .putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_AUDIO_SOURCE)
            recogniser.startListening(ask)
            done.invokeOnCancellation { finish() }
        }
    }

    /** The longest a transcription may take before it gives up. */
    private const val LIMIT_MS = 60_000L
}
