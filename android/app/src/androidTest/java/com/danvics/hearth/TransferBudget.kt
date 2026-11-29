package com.danvics.hearth

import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * Not part of the suite: the emulator lane's transfer budgets (N1), a
 * 64 MiB download (openFile of /Documents/Film.mp4) and a 64 MiB upload
 * through the app's core against the stand-in on the host, five times
 * each; the medians are recorded and the lane judges them (download at
 * least 40 MB/s, upload at least 25 MB/s).
 */
@RunWith(AndroidJUnit4::class)
class TransferBudget {
    @Test
    fun downloadAndUpload() = runBlocking {
        Device.resetStandin()
        val core = Device.signedInDemo()
        core.refreshFolder("/Documents")
        val down = ArrayList<Double>()
        val up = ArrayList<Double>()
        repeat(5) { i ->
            // A fresh copy each time: forget the one opened before.
            core.signOut()
            Device.signedInDemo()
            core.refreshFolder("/Documents")
            val t0 = System.nanoTime()
            val o = core.openFile("/Documents/Film.mp4")
            val s = (System.nanoTime() - t0) / 1e9
            val size = File(o.local).length()
            assertEquals(64L shl 20, size)
            down += size / 1e6 / s
            val staged = File(core.stagingDir(), "up-$i.bin")
            File(o.local).copyTo(staged, overwrite = true)
            val id = core.upload(staged.path, true, "/Documents", "Film copy $i.mp4", false)
            val t1 = System.nanoTime()
            val r = core.runTransfers(120_000u, listOf(id))
            val us = (System.nanoTime() - t1) / 1e9
            assertEquals(1u, r.finished)
            up += size / 1e6 / us
        }
        // The same bytes fetched by Android's own HTTP, to /dev/null and to
        // a file beside the core's copies: the device's network and disk
        // alone, for comparing with the core's download.
        val url = java.net.URL(Device.origin + "/api/v1/files/content?path=%2FDocuments%2FFilm.mp4")
        fun plain(sink: () -> java.io.OutputStream): Double {
            val c = url.openConnection() as java.net.HttpURLConnection
            c.setRequestProperty("Authorization", "Bearer s-demo")
            c.setRequestProperty("X-Hearth-Client", "app")
            val t = System.nanoTime()
            val n = c.inputStream.use { input -> sink().use { input.copyTo(it, 1 shl 20) } }
            return n / 1e6 / ((System.nanoTime() - t) / 1e9)
        }
        Device.record("diag-plain-http-to-null-mbs", plain { java.io.OutputStream.nullOutputStream() })
        val probe = File(File(core.stagingDir()), "probe.bin")
        Device.record("diag-plain-http-to-file-mbs", plain { probe.outputStream() })
        probe.delete()
        Device.record("transfer-download-64mib-median-mbs", down.sorted()[2])
        Device.record("transfer-upload-64mib-median-mbs", up.sorted()[2])
        Device.record("transfer-download-64mib-all-mbs-min", down.min())
        Device.record("transfer-upload-64mib-all-mbs-min", up.min())
    }
}
