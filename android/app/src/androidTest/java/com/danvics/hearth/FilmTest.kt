package com.danvics.hearth

import android.content.Context
import android.speech.tts.TextToSpeech
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.goTo
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.aloud.Aloud
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.util.regex.Pattern

/**
 * One-off: the two films Google Play asks for (the foreground services of
 * uploads and of read aloud), used as a person uses the app; the lane
 * records the screen and the sound beside it. Each caption is logged with
 * its time, to be laid over the picture afterwards.
 */
@RunWith(AndroidJUnit4::class)
class FilmTest {
    @get:org.junit.Rule val compose = createEmptyComposeRule()
    private val ctx: Context get() = InstrumentationRegistry.getInstrumentation().targetContext
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())

    private fun say(words: String) = println("FILM ${System.currentTimeMillis()} $words").also { android.util.Log.i("FILM", "${System.currentTimeMillis()} $words") }
    private fun hold(ms: Long) = Thread.sleep(ms)
    private fun slow(ms: Int) = check(Device.web("POST", "/standin/slow", """{"chunk_ms":$ms}""").first == 204)
    private fun shade(open: Boolean) { Device.readShell("cmd statusbar " + if (open) "expand-notifications" else "collapse"); hold(1_200) }

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
        Device.readShell("pm grant ${ctx.packageName} android.permission.POST_NOTIFICATIONS")
        for (f in listOf("Holiday_film.mp4", "School_play.mp4")) {
            val made = java.io.File(ctx.getExternalFilesDir(null), f).apply { outputStream().use { o -> val b = ByteArray(1 shl 20); repeat(240) { o.write(b) } } }
            Device.readShell("mkdir -p /sdcard/Download")
            Device.readShell("cp ${made.path} /sdcard/Download/$f")
            made.delete()
        }
        Device.readShell("content call --uri content://media --method scan_volume --arg external_primary")
    }

    @After fun tidy() { slow(0); Device.readShell("svc power stayon true"); device.wakeUp() }

    private fun pick(name: String) {
        compose.waitUntil(20_000) { compose.onAllNodes(hasTestTag("new")).fetchSemanticsNodes().isNotEmpty() || compose.onAllNodes(hasTestTag("plus")).fetchSemanticsNodes().isNotEmpty() }
        val plus = if (compose.onAllNodes(hasTestTag("plus")).fetchSemanticsNodes().isNotEmpty()) "plus" else "new"
        compose.onNodeWithTag(plus).performClick()
        compose.until("new-files")
        hold(1_500)
        compose.onNodeWithTag("new-files").performClick()
        check(device.wait(Until.hasObject(By.pkg(Pattern.compile(".*documentsui"))), 20_000)) { "picker" }
        hold(1_500)
        if (!device.hasObject(By.textContains(name))) {
            device.findObject(By.desc(Pattern.compile("Show roots", Pattern.CASE_INSENSITIVE)))?.click()
            hold(1_000)
            device.wait(Until.findObject(By.text("Downloads")), 5_000)?.click()
            hold(1_500)
        }
        val row = device.wait(Until.findObject(By.textContains(name)), 10_000)
        if (row == null) { Device.screencap("film-picker"); error("$name is not in the picker; Download has " + Device.readShell("ls -la /sdcard/Download")) }
        row.click()
        hold(500)
        // A single tap may only mark it: the picker's own Select then.
        device.findObject(By.text(Pattern.compile("select|open", Pattern.CASE_INSENSITIVE)))?.click()
    }

    @Test fun upload() {
        slow(4_000)
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            compose.onNodeWithTag("row:Documents").performClick()
            hold(2_000)
            say("START")
            say("The person chooses a file to upload to their own Hearth server")
            pick("Holiday")
            hold(1_500)
            say("They leave the app while the upload is running")
            device.pressHome()
            hold(2_000)
            say("The upload goes on. The notification names the file and shows its progress")
            shade(true)
            check(device.wait(Until.hasObject(By.textContains("Uploading")), 15_000)) { "no notification" }
            Device.screencap("film-uploading")
            val gone = device.wait(Until.gone(By.textContains("Uploading")), 120_000)
            check(gone) { "it never ended" }
            say("Finished: the service stops and its notification goes away")
            hold(3_000)
            shade(false)
            Device.readShell("am start -n ${ctx.packageName}/com.danvics.hearth.app.MainActivity")
            say("The file has arrived")
            compose.row("Holiday_film.mp4", 30_000)
            hold(3_500)

            say("A second upload, which the person stops")
            pick("School")
            hold(1_500)
            device.pressHome()
            hold(1_500)
            shade(true)
            check(device.wait(Until.hasObject(By.textContains("Uploading")), 15_000)) { "no second notification" }
            hold(4_000)
            say("Cancel in the notification stops it at once")
            hold(1_500)
            (device.findObject(By.text(Pattern.compile("cancel", Pattern.CASE_INSENSITIVE))) ?: run {
                device.findObject(By.desc(Pattern.compile("expand", Pattern.CASE_INSENSITIVE)))?.click()
                device.wait(Until.findObject(By.text(Pattern.compile("cancel", Pattern.CASE_INSENSITIVE))), 5_000)
            }).click()
            check(device.wait(Until.gone(By.textContains("Uploading")), 60_000)) { "not cancelled" }
            say("The service has stopped and the notification is gone")
            hold(3_500)
            shade(false)
            say("END")
            hold(1_000)
        }
    }

    @Test fun aloud() {
        // The phone's own voice, ready before the film starts.
        val up = java.util.concurrent.CountDownLatch(1)
        var status = -1
        val tts = TextToSpeech(ctx) { status = it; up.countDown() }
        up.await(60, java.util.concurrent.TimeUnit.SECONDS)
        println("FILM-TTS status $status engine ${tts.defaultEngine} voice ${runCatching { tts.voice }.getOrNull()}")
        tts.shutdown()
        Device.launch().use {
            compose.password("demo", "demo")
            compose.goTo("nav:library")
            compose.until("book:Harbour Lights")
            hold(2_000)
            say("START")
            say("The person opens a book from their library")
            compose.onNodeWithTag("book:Harbour Lights").performClick()
            compose.until("reader-aloud")
            hold(3_000)
            say("They press Read aloud, and the phone speaks the book")
            compose.onNodeWithTag("reader-aloud").performClick()
            compose.until("aloud-bar")
            compose.waitUntil(30_000) { Aloud.state.value?.piece != null }
            val first = Aloud.state.value!!.piece!!.start
            compose.waitUntil(60_000) { (Aloud.state.value?.piece?.start ?: 0u) > first }
            say("They leave the app: the book is still spoken")
            device.pressHome()
            hold(6_000)
            say("The media notification shows the book, with Pause")
            shade(true)
            hold(5_000)
            Device.screencap("film-aloud")
            shade(false)
            say("The screen is turned off: the book is still spoken")
            val before = Aloud.state.value!!.piece!!.start
            device.sleep()
            hold(12_000)
            check((Aloud.state.value?.piece?.start ?: 0u) > before) { "it stopped with the screen off" }
            device.wakeUp()
            Device.readShell("wm dismiss-keyguard")
            hold(1_500)
            shade(true)
            hold(1_500)
            say("Pause in the notification stops it")
            hold(1_000)
            device.wait(Until.findObject(By.desc(Pattern.compile("pause", Pattern.CASE_INSENSITIVE))), 10_000).click()
            compose.waitUntil(10_000) { Aloud.state.value?.playing == false }
            hold(5_000)
            // The notification opens the book it reads.
            device.wait(Until.findObject(By.textContains("Harbour Lights")), 10_000).click()
            hold(1_500)
            say("Back in the book, Stop ends reading aloud and its service")
            compose.until("aloud-stop")
            hold(1_500)
            compose.onNodeWithTag("aloud-stop").performClick()
            hold(1_500)
            shade(true)
            say("The notification is gone")
            hold(3_500)
            shade(false)
            say("END")
            hold(1_000)
        }
    }
}
