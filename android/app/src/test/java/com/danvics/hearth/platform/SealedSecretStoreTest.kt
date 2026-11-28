package com.danvics.hearth.platform

import com.danvics.hearth.PlainSealer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import javax.crypto.spec.SecretKeySpec

class SealedSecretStoreTest {
    @get:Rule val tmp = TemporaryFolder()

    private fun file() = File(tmp.root, "secrets.bin")

    @Test
    fun keepsValuesAcrossInstances() {
        val a = SealedSecretStore(file(), PlainSealer())
        a.set("session", "s-demo")
        a.set("account", "{\"name\":\"Zoë\"}")
        a.delete("missing")
        val b = SealedSecretStore(file(), PlainSealer())
        assertEquals("s-demo", b.get("session"))
        assertEquals("{\"name\":\"Zoë\"}", b.get("account"))
        b.delete("session")
        assertNull(SealedSecretStore(file(), PlainSealer()).get("session"))
    }

    @Test
    fun theFileIsSealed() {
        SealedSecretStore(file(), PlainSealer()).set("session", "s-secret-token")
        assertFalse(String(file().readBytes(), Charsets.ISO_8859_1).contains("s-secret-token"))
        assertFalse(File(file().path + ".new").exists())
    }

    @Test
    fun anotherKeyReadsAsEmpty() {
        SealedSecretStore(file(), PlainSealer()).set("session", "s-demo")
        val other = PlainSealer(SecretKeySpec(ByteArray(32) { 7 }, "AES"))
        assertNull(SealedSecretStore(file(), other).get("session"))
    }

    @Test
    fun encodingRoundTrips() {
        val m = mapOf("a" to "", "ключ" to "значение", "long" to "x".repeat(70_000))
        assertEquals(m, SealedSecretStore.decode(SealedSecretStore.encode(m)))
    }
}
