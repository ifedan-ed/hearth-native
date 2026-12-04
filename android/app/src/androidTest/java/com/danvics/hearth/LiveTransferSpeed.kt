package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.until
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import kotlin.random.Random

/**
 * Not part of the suite: a 200 MB upload through the app's core against
 * live Hearth, with the lane's temporary account (live, HN_ONLY=speed),
 * then its download three times as one stream and three times as ranges,
 * by turns, so both meet the same link in the same run (the core's test
 * setting set_downloads_one_stream_for_test, which the apps never set).
 * The file is made by the test (random bytes, as a video's are) and
 * removed by it; MB/s of each round and the medians go to the budgets
 * file.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveTransferSpeed {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @Test
    fun twoHundredMegabytes() {
        val live = Device.readShell("cat /data/local/tmp/hearth-live").lines()
        check(live.size >= 2 && live[0].isNotEmpty()) { "no live account: run it with android.sh live, HN_ONLY=speed" }
        val (user, password) = live
        Device.launch().use {
            compose.until("login")
            compose.onNodeWithTag("login").performScrollTo().performTextInput(user)
            compose.onNodeWithTag("password").performScrollTo().performTextInput(password)
            compose.onNodeWithTag("password").performImeAction()
            compose.files()
            val core = Device.services().hearth
            runBlocking {
                val size = 200_000_000L
                val video = File(core.stagingDir(), "speed.bin")
                video.outputStream().buffered(1 shl 20).use { out ->
                    val block = ByteArray(1 shl 20)
                    var left = size
                    while (left > 0) {
                        Random.nextBytes(block)
                        val n = minOf(left, block.size.toLong()).toInt()
                        out.write(block, 0, n)
                        left -= n
                    }
                }
                val name = "Native speed test ${System.currentTimeMillis()}.bin"
                val id = core.upload(video.path, true, "/", name, false)
                val t0 = System.nanoTime()
                while (core.runTransfers(600_000u, listOf(id)).finished == 0u) {
                    check((System.nanoTime() - t0) / 1e9 < 1800) { "the upload did not finish in 30 minutes" }
                }
                val up = size / 1e6 / ((System.nanoTime() - t0) / 1e9)
                Device.record("live-upload-200mb-mbs", up)
                core.refreshFolder("/")
                // One download of the file, as one stream or as ranges: MB/s.
                suspend fun download(oneStream: Boolean, round: Int): Double {
                    core.setDownloadsOneStreamForTest(oneStream)
                    val dest = File(core.stagingDir(), "speed-down-$round-$oneStream.bin")
                    val got = core.downloadTo("/$name", dest.path)
                    val t1 = System.nanoTime()
                    while (core.runTransfers(600_000u, listOf(got)).finished == 0u) {
                        check((System.nanoTime() - t1) / 1e9 < 1800) { "the download did not finish in 30 minutes" }
                    }
                    val mbs = size / 1e6 / ((System.nanoTime() - t1) / 1e9)
                    assertEquals(size, dest.length())
                    dest.delete()
                    return mbs
                }
                val one = mutableListOf<Double>()
                val ranges = mutableListOf<Double>()
                try {
                    for (round in 1..3) {
                        one += download(oneStream = true, round).also { Device.record("live-download-200mb-one-stream-r$round-mbs", it) }
                        ranges += download(oneStream = false, round).also { Device.record("live-download-200mb-ranges-r$round-mbs", it) }
                    }
                } finally {
                    core.setDownloadsOneStreamForTest(false)
                    core.delete("/$name")
                }
                Device.record("live-download-200mb-one-stream-median-mbs", one.sorted()[1])
                Device.record("live-download-200mb-ranges-median-mbs", ranges.sorted()[1])
                // The lane's budget reads the ranges' median.
                Device.record("live-download-200mb-mbs", ranges.sorted()[1])
            }
        }
    }
}
