package com.danvics.hearth.notes

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import java.io.File
import java.io.RandomAccessFile

/**
 * A voice note for Quick capture: the microphone recorded as 16 kHz mono
 * 16-bit PCM into a WAV file, the shape the system's on-device speech
 * recognition reads (so the recording is transcribed after it is made,
 * from the same samples, without a second pass of the microphone: the
 * shared OnDeviceSpeech, which Hearth Talk's voice notes use too).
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
