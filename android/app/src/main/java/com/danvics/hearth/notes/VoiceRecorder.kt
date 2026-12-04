package com.danvics.hearth.notes

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import java.io.File
import java.io.RandomAccessFile
import kotlin.coroutines.resume
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * A voice note for Quick capture: the microphone recorded as 16 kHz mono
 * 16-bit PCM into a WAV file, the shape the system's on-device speech
 * recognition reads (so the recording is transcribed after it is made,
 * from the same samples, without a second pass of the microphone).
 */
class VoiceRecorder(private val dir: File) {
    private var record: AudioRecord? = null
    private var thread: Thread? = null
    @Volatile private var going = false

    /** The recording's file while it is made and after (WAV). */
    var file: File? = null
        private set

    /** When the recording started (for the timer), or 0. */
    var startedAt: Long = 0
        private set

    /** Starts recording (RECORD_AUDIO must be granted). */
    @SuppressLint("MissingPermission")
    fun start() {
        dir.mkdirs()
        val out = File(dir, "voice-${System.nanoTime()}.wav")
        val size = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT).coerceAtLeast(4096)
        val r = AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, size * 2)
        record = r
        file = out
        going = true
        startedAt = System.currentTimeMillis()
        r.startRecording()
        thread = Thread({
            RandomAccessFile(out, "rw").use { f ->
                f.write(ByteArray(WAV_HEAD))
                val buf = ByteArray(size)
                while (going) {
                    val n = r.read(buf, 0, buf.size)
                    if (n > 0) f.write(buf, 0, n)
                }
                writeHead(f, (f.length() - WAV_HEAD).toInt())
            }
        }, "voice-note").apply { start() }
    }

    /** Stops; answers the WAV file (null when nothing was recorded). */
    fun stop(): File? {
        going = false
        thread?.join()
        record?.run { stop(); release() }
        record = null
        thread = null
        startedAt = 0
        return file?.takeIf { it.length() > WAV_HEAD }
    }

    /** Stops and throws the recording away. */
    fun discard() {
        stop()?.delete()
        file = null
    }

    companion object {
        /** The sample rate speech recognition reads best. */
        const val RATE = 16_000
        private const val WAV_HEAD = 44

        /** A RIFF/WAVE header for [data] bytes of 16 kHz mono 16-bit PCM. */
        private fun writeHead(f: RandomAccessFile, data: Int) {
            val b = java.nio.ByteBuffer.allocate(WAV_HEAD).order(java.nio.ByteOrder.LITTLE_ENDIAN)
            b.put("RIFF".toByteArray()).putInt(36 + data).put("WAVE".toByteArray())
            b.put("fmt ".toByteArray()).putInt(16).putShort(1).putShort(1).putInt(RATE).putInt(RATE * 2).putShort(2).putShort(16)
            b.put("data".toByteArray()).putInt(data)
            f.seek(0)
            f.write(b.array())
        }
    }
}

/**
 * The system's on-device speech recognition over a recording (Android 13
 * and later, where the phone has an on-device recogniser: its audio-source
 * extras read a file's samples). Answers the words, or "" where the phone
 * cannot transcribe on the device: the recording is kept either way.
 */
object Transcriber {
    /** Whether this phone transcribes on the device. */
    @ChecksSdkIntAtLeast(api = Build.VERSION_CODES.TIRAMISU)
    fun available(context: Context): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && SpeechRecognizer.isOnDeviceRecognitionAvailable(context)

    /** [wav]'s words (a WAV from [VoiceRecorder]). */
    suspend fun transcribe(context: Context, wav: File): String {
        if (!available(context)) return ""
        // The samples after the header, as the recogniser reads them.
        val pcm = withContext(Dispatchers.IO) {
            File(wav.parentFile, wav.nameWithoutExtension + ".pcm").also { out ->
                wav.inputStream().use { input -> input.skip(44); out.outputStream().use { input.copyTo(it) } }
            }
        }
        try {
            return withTimeoutOrNull(LIMIT_MS) { recognise(context, pcm) }.orEmpty()
        } finally {
            pcm.delete()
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
                .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, VoiceRecorder.RATE)
                // The whole recording, pause after pause, not only its
                // first sentence.
                .putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_AUDIO_SOURCE)
            recogniser.startListening(ask)
            done.invokeOnCancellation { finish() }
        }
    }

    /** The longest a transcription may take before the recording is kept
     *  without words. */
    private const val LIMIT_MS = 60_000L
}
