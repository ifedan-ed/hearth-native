package com.danvics.hearth.talk

import android.app.NotificationManager
import android.content.Intent
import android.graphics.BitmapFactory
import android.graphics.ImageFormat
import android.graphics.Rect
import android.graphics.YuvImage
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.util.Base64
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.talk.app.OnCall
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.platform.Calls
import io.livekit.android.LiveKit
import io.livekit.android.RoomOptions
import io.livekit.android.e2ee.BaseKeyProvider
import io.livekit.android.e2ee.E2EEOptions
import io.livekit.android.room.Room
import io.livekit.android.room.track.Track
import io.livekit.android.room.track.VideoTrack
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import livekit.org.webrtc.VideoFrame
import livekit.org.webrtc.VideoSink
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.concurrent.atomic.AtomicInteger
import java.util.regex.Pattern
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * This phone's screen shared with someone else in a call, over a LiveKit
 * server the lane starts (talk_share in ci/lanes/android.sh): the system's
 * question answered as a person answers it, and the other side a room of its
 * own with the call's key, which counts the frames it could open. Not in the
 * suite's own runs, as they have no LiveKit.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ShareScreenTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val ctx get() = instrumentation.targetContext
    private val notices get() = checkNotNull(ctx.getSystemService(NotificationManager::class.java)).activeNotifications

    private val secret = InstrumentationRegistry.getArguments().getString("livekitSecret") ?: error("run by the lane's talk_share")

    /** A room of this run's own: a failed run's people are still in theirs. */
    private val roomName = "share-${System.currentTimeMillis()}"

    /** A LiveKit token, signed with the lane server's key. */
    private fun token(who: String): String {
        fun part(bytes: ByteArray) = Base64.encodeToString(bytes, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
        val body = JSONObject().put("iss", "test").put("sub", who).put("name", who).put("exp", System.currentTimeMillis() / 1000 + 3600)
            .put("video", JSONObject().put("room", roomName).put("roomJoin", true).put("canPublish", true).put("canSubscribe", true).put("canPublishData", true))
        val said = part("""{"alg":"HS256","typ":"JWT"}""".toByteArray()) + "." + part(body.toString().toByteArray())
        val mac = Mac.getInstance("HmacSHA256").apply { init(SecretKeySpec(secret.toByteArray(), "HmacSHA256")) }
        return said + "." + part(mac.doFinal(said.toByteArray()))
    }

    /** The other person: what reaches them of the app's person. */
    private inner class Other {
        private val room: Room
        val frames = AtomicInteger()
        @Volatile private var last: ByteArray? = null
        @Volatile var size = ""
        private var watched: VideoTrack? = null
        private val sink = VideoSink { frame ->
            frames.incrementAndGet()
            size = "${frame.rotatedWidth}x${frame.rotatedHeight}"
            last = jpeg(frame)
        }

        init {
            LiveKit.init(ctx)
            val keys = BaseKeyProvider(ratchetSalt = "LKFrameEncryptionKey", ratchetWindowSize = 0, enableSharedKey = true)
            room = LiveKit.create(ctx, RoomOptions(adaptiveStream = false, e2eeOptions = E2EEOptions(keyProvider = keys)))
            keys.rtcKeyProvider.setSharedKey(0, ByteArray(32))
            runBlocking(Dispatchers.Main) { room.connect(URL, token("Ada")) }
        }

        private fun publication(source: Track.Source) = room.remoteParticipants.values.firstOrNull()?.getTrackPublication(source)

        /** The shared screen as it comes, its frames counted from here. */
        fun screen(): Boolean {
            val track = publication(Track.Source.SCREEN_SHARE)?.track as? VideoTrack
            if (track !== watched) {
                watched = track
                frames.set(0)
                last = null
                track?.addRenderer(sink)
            }
            return track != null
        }

        fun hears(): Boolean = publication(Track.Source.MICROPHONE)?.let { it.subscribed && !it.muted } == true

        /** The last frame, among the screenshots. */
        fun keep(name: String) {
            val bytes = checkNotNull(last) { "no frame" }
            val dir = checkNotNull(ctx.getExternalFilesDir("shots"))
            File(dir, "$name.png").outputStream().use { BitmapFactory.decodeByteArray(bytes, 0, bytes.size).compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
        }

        fun leave() = runBlocking(Dispatchers.Main) { room.disconnect() }

        private fun jpeg(frame: VideoFrame): ByteArray {
            val i420 = checkNotNull(frame.buffer.toI420())
            val (w, h) = (i420.width and -2) to (i420.height and -2)
            val nv21 = ByteArray(w * h * 3 / 2)
            for (y in 0 until h) for (x in 0 until w) nv21[y * w + x] = i420.dataY.get(y * i420.strideY + x)
            var at = w * h
            for (y in 0 until h / 2) for (x in 0 until w / 2) {
                nv21[at++] = i420.dataV.get(y * i420.strideV + x)
                nv21[at++] = i420.dataU.get(y * i420.strideU + x)
            }
            i420.release()
            return ByteArrayOutputStream().also { YuvImage(nv21, ImageFormat.NV21, w, h, null).compressToJpeg(Rect(0, 0, w, h), 85, it) }.toByteArray()
        }
    }

    /** Talk is drawn only while the composition's clock is waited on; behind
     *  another app there is none. */
    private fun pause(ms: Long) {
        val until = SystemClock.uptimeMillis() + ms
        try {
            compose.waitUntil(ms + 5_000) { SystemClock.uptimeMillis() >= until }
        } catch (_: IllegalStateException) {
            Thread.sleep(maxOf(0L, until - SystemClock.uptimeMillis()))
        }
    }

    private fun waitFor(what: String, ms: Long = 20_000, ok: () -> Boolean) {
        val until = SystemClock.uptimeMillis() + ms
        while (!ok()) {
            check(SystemClock.uptimeMillis() < until) { "not within ${ms / 1000} s: $what" }
            pause(100)
        }
    }

    private fun shell(cmd: String): String =
        ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand(cmd)).use { it.readBytes().decodeToString() }

    private fun find(what: BySelector, ms: Long = 10_000) = checkNotNull(device.wait(Until.findObject(what), ms)) { "not on the screen: $what" }

    /** The system's question: the whole screen, and yes. */
    private fun agree() {
        find(By.res("android:id/button1"))
        Shots.shot("share-asked")
        device.findObject(By.res(Pattern.compile("com\\.android\\.systemui:id/screen_share_mode_(options|spinner)")))?.let {
            it.click()
            find(By.text(Pattern.compile("(?i).*entire screen.*"))).click()
            device.waitForIdle()
        }
        find(By.res("android:id/button1")).click()
    }

    /** Nothing captures the screen any more, and nothing says so. */
    private fun nothingLeft(other: Other) {
        waitFor("the other side's picture goes") { !other.screen() }
        waitFor("the notification goes") { notices.none { it.id == Calls.SHARING_ID } }
        waitFor("the system's capture is over") { !shell("dumpsys media_projection").contains(ctx.packageName) }
    }

    @Test
    fun theScreenIsSharedOverAnyAppUntilItIsStopped() {
        val launch = Intent(ctx, TalkActivity::class.java).putExtra("hearth.talk.samples", true)
            .putExtra("hearth.talk.samples.callUrl", URL).putExtra("hearth.talk.samples.callToken", token("me"))
        val other = Other()
        ActivityScenario.launch<TalkActivity>(launch).use { Shots.guard("share") {
            compose.until("pinned:Ada Okafor")
            compose.onNodeWithTag("pinned:Ada Okafor").performClick()
            compose.until("voice-call")
            compose.onNodeWithTag("voice-call").performClick()
            compose.until("call")
            compose.waitUntil(30_000) { other.hears() }
            val model = checkNotNull(OnCall.call.value).model
            Shots.shot("share-before")

            // No: nothing is shared, the call goes on.
            compose.onNodeWithTag("call-share").performClick()
            find(By.res("android:id/button2")).click()
            compose.untilBack("call-share")
            compose.waitUntilAtLeastOneExists(hasTestTag("call-share") and hasStateDescription("off"), 5_000)
            assertTrue(!other.screen() && !model.ui.value.shareFailed)

            // Yes: the other side opens the frames, encrypted with the call's key.
            compose.onNodeWithTag("call-share").performClick()
            agree()
            waitFor("the screen is shared") { model.ui.value.sharing }
            waitFor("its frames open at the other side") { other.screen() && other.frames.get() > 5 }
            compose.untilBack("call-sharing")
            Shots.shot("share-on")

            // Over another app, still shared and still heard.
            device.pressHome()
            device.waitForIdle()
            Thread.sleep(2_000)
            shell("am start -a android.settings.SETTINGS")
            Thread.sleep(4_000)
            val before = other.frames.get()
            shell("input swipe 500 1200 500 500")
            waitFor("frames from another app") { other.frames.get() > before + 2 }
            Thread.sleep(3_000)
            other.keep("share-received-${if (Shots.wide) "tablet" else "phone"}")
            val upright = device.displayHeight > device.displayWidth
            val (w, h) = other.size.split("x").map(String::toInt)
            Shots.note("share", "the other side got ${other.frames.get()} frames, the last ${other.size}")
            assertEquals("the screen's own shape", upright, h > w)
            assertTrue("the call's sound goes on", other.hears() && model.ui.value.microphone)

            // Stop sharing on the notification, over that app.
            device.openNotification()
            val said = find(By.text("Sharing your screen"))
            Thread.sleep(1_000)
            Shots.shot("share-shade")
            if (!device.hasObject(By.text(STOP))) {
                val at = said.visibleCenter
                device.swipe(at.x, at.y, at.x, at.y + device.displayHeight / 5, 40)
            }
            find(By.text(STOP))
            Shots.shot("share-shade-stop")
            device.findObject(By.text(STOP)).click()
            shell("cmd statusbar collapse")
            waitFor("the share ends") { !model.ui.value.sharing }
            nothingLeft(other)
            assertTrue("the call goes on", other.hears())

            // The system's own Stop.
            shell("am start -n ${ctx.packageName}/com.danvics.hearth.talk.app.TalkActivity")
            compose.untilBack("call-share")
            compose.onNodeWithTag("call-share").performClick()
            agree()
            waitFor("shared again") { model.ui.value.sharing && other.screen() && other.frames.get() > 2 }
            stopBySystem()
            waitFor("the system's Stop is heard") { !model.ui.value.sharing }
            nothingLeft(other)
            assertTrue("the call goes on, and nothing failed", other.hears() && !model.ui.value.shareFailed)

            // Hanging up ends it too.
            compose.untilBack("call-share")
            compose.onNodeWithTag("call-share").performClick()
            agree()
            waitFor("shared a third time") { model.ui.value.sharing && other.screen() && other.frames.get() > 2 }
            compose.untilBack("call-end")
            compose.onNodeWithTag("call-end").performClick()
            nothingLeft(other)
            compose.waitUntilDoesNotExist(hasTestTag("call"), 10_000)
            assertNull(Calls.connection.value)
        } }
        other.leave()
    }

    /** The system's own control: Quick Settings' Cast tile, which ends what
     *  captures the screen. It is not on the first page. */
    private fun stopBySystem() {
        shell("cmd statusbar expand-settings")
        val row = find(By.text("Internet")).visibleCenter.y
        Thread.sleep(1_000)
        val tiles = device.findObject(By.res("com.android.systemui:id/qs_pager"))?.visibleBounds ?: Rect(0, 0, device.displayWidth, device.displayHeight)
        var pages = 0
        while (!device.hasObject(By.text(CAST)) && pages++ < 3) {
            device.swipe(tiles.left + tiles.width() * 9 / 10, row, tiles.left + tiles.width() / 10, row, 20)
            Thread.sleep(1_500)
            Shots.shot("share-system-page-$pages")
        }
        val tile = find(By.text(CAST))
        Shots.shot("share-system-stop")
        tile.click()
        Thread.sleep(1_000)
        Shots.shot("share-system-stopped")
        shell("cmd statusbar collapse")
    }

    private companion object {
        const val URL = "ws://127.0.0.1:7880"
        val STOP: Pattern = Pattern.compile("(?i)stop sharing")
        val CAST: Pattern = Pattern.compile("(?i)(screen )?cast")
    }
}
