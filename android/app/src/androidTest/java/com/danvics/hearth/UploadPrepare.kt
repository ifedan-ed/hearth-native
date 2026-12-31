package com.danvics.hearth

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.transfers.Uploads
import kotlinx.coroutines.runBlocking
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not tests of their own: the emulator lane's preparations for
 * transfers_check, which starts the app plainly (not under test). Each
 * signs in as demo and leaves something for that app to send.
 */
@RunWith(AndroidJUnit4::class)
class UploadPrepare {
    @Test
    fun signInAndQueue() {
        Device.resetStandin()
        val core = Device.signedInDemo()
        val f = Uploads.stage(core, "Leaving.bin")
        f.outputStream().use { out -> repeat(300) { out.write(ByteArray(1 shl 20)) } }
        core.upload(f.path, true, "/Documents", "Leaving.bin", false)
    }

    /** Without Hearth (which the lane brings back): a folder made, a
     *  folder kept offline, and an upload that outlasts one catch-up. */
    @Test
    fun signInAndChangeOffline() {
        Device.resetStandin()
        val core = Device.signedInDemo()
        runBlocking { listOf("/", "/Documents", "/Photos").forEach { core.refreshFolder(it) } }
        Device.network(false)
        runBlocking { core.makeFolder("/Documents", "Made offline") }
        core.keepOffline("/Photos", true)
        val f = Uploads.stage(core, "Offline.bin")
        f.outputStream().use { out -> repeat(300) { out.write(ByteArray(1 shl 20)) } }
        core.upload(f.path, true, "/Documents", "Offline.bin", false)
    }
}
