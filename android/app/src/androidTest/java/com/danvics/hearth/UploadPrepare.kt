package com.danvics.hearth

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.transfers.Uploads
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not a test of its own: the emulator lane's preparation for
 * transfers_check. It signs in as demo and leaves a large upload queued,
 * for the app started plainly (not under test) to send.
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
}
