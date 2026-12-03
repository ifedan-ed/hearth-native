package com.danvics.hearth.platform

import com.danvics.hearth.core.SecretStore
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.io.IOException
import java.security.GeneralSecurityException

/**
 * The core's secret store (the session's token, the kept account, the
 * sync device's token): every value in one file, sealed as a whole by
 * [sealer].
 *
 * One file and one seal, not one per key: the cold start reads the token
 * and the account, and a single Keystore operation is what the 400 ms
 * budget can afford. The values are held in memory after the first read;
 * each change rewrites the file through a temporary one and a rename, so
 * a crash leaves the old file or the new one, never half of either.
 *
 * A file that cannot be opened (the Keystore key is gone, as after the
 * device's lock screen is removed on some phones) reads as empty: the
 * app shows sign-in, which is all that can be done without the key.
 */
class SealedSecretStore(private val file: File, private val sealer: Sealer) : SecretStore {
    private val lock = Any()
    private var values: MutableMap<String, String>? = null

    override fun get(key: String): String? = synchronized(lock) { loaded()[key] }

    override fun set(key: String, value: String) = synchronized(lock) {
        val m = loaded()
        if (m[key] != value) {
            m[key] = value
            write(m)
        }
    }

    override fun delete(key: String) = synchronized(lock) {
        val m = loaded()
        if (m.remove(key) != null) write(m)
    }

    /** A wiped device: every value, the file and the key go. */
    fun wipe() = synchronized(lock) {
        values = mutableMapOf()
        file.delete()
        File(file.path + ".new").delete()
        sealer.destroy()
    }

    private fun loaded(): MutableMap<String, String> = values ?: read().also { values = it }

    private fun read(): MutableMap<String, String> {
        if (!file.exists()) return mutableMapOf()
        return try {
            decode(sealer.open(file.readBytes()))
        } catch (e: GeneralSecurityException) {
            mutableMapOf()
        } catch (e: IOException) {
            mutableMapOf()
        }
    }

    private fun write(m: Map<String, String>) {
        file.parentFile?.mkdirs()
        val tmp = File(file.path + ".new")
        tmp.writeBytes(sealer.seal(encode(m)))
        if (!tmp.renameTo(file)) throw IOException("secret store: cannot replace ${file.name}")
    }

    // Public for the Hearth app's tests (they live in another module).
    companion object {
        private const val FORMAT = 1

        /** Format 1: the count, then each key and value as UTF-8 with its length. */
        fun encode(m: Map<String, String>): ByteArray {
            val bytes = ByteArrayOutputStream()
            DataOutputStream(bytes).use { out ->
                out.writeInt(FORMAT)
                out.writeInt(m.size)
                for ((k, v) in m) {
                    for (s in arrayOf(k, v)) {
                        val b = s.toByteArray(Charsets.UTF_8)
                        out.writeInt(b.size)
                        out.write(b)
                    }
                }
            }
            return bytes.toByteArray()
        }

        fun decode(b: ByteArray): MutableMap<String, String> {
            val input = DataInputStream(ByteArrayInputStream(b))
            if (input.readInt() != FORMAT) throw IOException("secret store: unknown format")
            val n = input.readInt()
            val m = LinkedHashMap<String, String>(n)
            fun text(): String = ByteArray(input.readInt()).also { input.readFully(it) }.toString(Charsets.UTF_8)
            repeat(n) { m[text()] = text() }
            return m
        }
    }
}
