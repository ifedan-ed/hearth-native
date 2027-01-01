package com.danvics.hearth.talk

import android.app.NotificationManager
import android.content.Intent
import android.telecom.Connection
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.model.CallInvite
import com.danvics.hearth.talk.platform.CallPush
import com.danvics.hearth.talk.platform.Calls
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A call coming in is seen wherever the person is (a phone, 2027-01-01:
 * two calls to a chat open in front showed nothing): in Talk itself when
 * it is in front, whatever its notification does (do not disturb hides
 * it), else by the notification. The sound follows the phone's own do not
 * disturb. What Android did each time is in ring-<prefix>.txt by the shots.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class CallRingTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val ctx get() = instrumentation.targetContext
    private val shade get() = checkNotNull(ctx.getSystemService(NotificationManager::class.java))

    @Before fun disturbable() = disturb(true)

    @After fun over() {
        disturb(true)
        instrumentation.runOnMainSync { Calls.hangUp(ctx) }
    }

    private fun disturb(on: Boolean) {
        device.executeShellCommand("cmd notification set_dnd ${if (on) "off" else "priority"}")
        val wanted = if (on) NotificationManager.INTERRUPTION_FILTER_ALL else NotificationManager.INTERRUPTION_FILTER_PRIORITY
        val until = System.currentTimeMillis() + 5_000
        while (shade.currentInterruptionFilter != wanted && System.currentTimeMillis() < until) Thread.sleep(100)
        assertEquals("do not disturb", wanted, shade.currentInterruptionFilter)
    }

    private fun incoming(call: Long, room: Long, name: String) =
        instrumentation.runOnMainSync { Calls.incoming(ctx, CallInvite(call, room, 2, name, video = false)) }

    private fun rings(call: Long) {
        val until = System.currentTimeMillis() + 20_000
        fun now() = Calls.connection.value?.let { it.callId == call && it.state == Connection.STATE_RINGING } == true
        while (!now() && System.currentTimeMillis() < until) Thread.sleep(50)
        assertTrue("call $call does not ring", now())
        // The ring before's can still be there for a moment: this one's stays.
        fun stays() = noticed() && run { Thread.sleep(500); noticed() }
        while (!stays() && System.currentTimeMillis() < until) Thread.sleep(50)
        assertTrue("call $call has no notification", noticed())
    }

    private fun noticed() = shade.activeNotifications.any { it.notification.channelId == Calls.CHANNEL_RING }

    /** Whether the phone plays a ringtone now. */
    private fun sounds(withinMs: Long = 0): Boolean {
        val until = System.currentTimeMillis() + withinMs
        while (!ringtone()) {
            if (System.currentTimeMillis() >= until) return false
            Thread.sleep(200)
        }
        return true
    }

    private fun ringtone() = device.executeShellCommand("dumpsys audio").lines()
        .any { "state:started" in it && "USAGE_NOTIFICATION_RINGTONE" in it }

    /** The ring is in Talk itself, untapped. The screen is kept either way. */
    private fun showsInTalk(name: String) {
        val shown = runCatching { compose.until("ring-answer") }
        keep(name)
        shown.getOrThrow()
    }

    /** The screen kept once Android had time for its banner, and what it
     *  made of the ring. */
    private fun keep(name: String) {
        Thread.sleep(2_000)
        Shots.shot("ring-$name")
        val banner = device.hasObject(By.pkg("com.android.systemui").text("Hearth Talk"))
        Shots.note("ring", "$name: banner=$banner sounds=${sounds()} dnd=${shade.currentInterruptionFilter} allowed=${shade.areNotificationsEnabled()}")
    }

    private fun gone() = compose.waitUntilDoesNotExist(hasTestTag("ring"), 5_000)

    private fun openAda() {
        compose.until("pinned:Ada Okafor")
        compose.onNodeWithTag("pinned:Ada Okafor").performClick()
        compose.until("voice-call")
    }

    /** In front on that very chat, something half written: the ring shows
     *  in Talk untapped; declined, the chat is as it was. */
    @Test
    fun onThatChatItShowsInTalk() {
        Shots.samples().use { Shots.guard("ring-chat") {
            openAda()
            compose.onNodeWithTag("field").performTextInput("On my")
            incoming(921, 2, "Ada Okafor")
            rings(921)
            showsInTalk("chat")
            compose.onNodeWithTag("ring-decline").performClick()
            gone()
            compose.onNodeWithTag("field").assertTextContains("On my")
        } }
    }

    /** The same at night: do not disturb hides the notification and keeps
     *  the phone quiet; Talk shows the call all the same. */
    @Test
    fun notDisturbedItShowsInTalkWithoutASound() {
        Shots.samples().use { Shots.guard("ring-dnd") {
            openAda()
            disturb(false)
            incoming(922, 2, "Ada Okafor")
            rings(922)
            showsInTalk("chat-dnd")
            assertTrue("rings aloud in do not disturb", !sounds())
            compose.onNodeWithTag("ring-answer").performClick()
            compose.until("call")
        } }
    }

    /** On the chat list, and over an open sheet. */
    @Test
    fun onTheListAndOverASheetItShows() {
        Shots.samples().use { Shots.guard("ring-list") {
            compose.until("row:Grace Bello")
            incoming(923, 2, "Ada Okafor")
            rings(923)
            showsInTalk("list")
            compose.onNodeWithTag("ring-decline").performClick()
            gone()
            openAda()
            compose.onNodeWithTag("attach").performClick()
            compose.waitForIdle()
            incoming(924, 4, "Grace Bello")
            rings(924)
            showsInTalk("sheet")
            compose.onNodeWithTag("ring-decline").performClick()
            gone()
        } }
    }

    /** One after another: after a call placed here ended, after one
     *  declined, and after one nobody took; each told twice (the live
     *  stream's word, then the push's). */
    @Test
    fun oneSoonAfterAnotherRings() {
        Shots.samples().use { Shots.guard("ring-next") {
            openAda()
            compose.onNodeWithTag("voice-call").performClick()
            compose.until("call")
            compose.waitUntil(20_000) { Calls.connection.value != null }
            compose.onNodeWithTag("call-end").performClick()
            for (call in 931L..934L) {
                incoming(call, 2, "Ada Okafor")
                push(call, "Ada Okafor", 2)
                rings(call)
                if (call == 931L) showsInTalk("next") else compose.until("ring-answer")
                if (call % 2 == 0L) compose.onNodeWithTag("ring-decline").performClick()
                else instrumentation.runOnMainSync { Calls.ringStopped(ctx, call, answered = false) }
            }
            gone()
        } }
    }

    /** Someone hangs up and calls again at once: the second call is told
     *  while the first still rings here, takes its place and rings, every
     *  time (the system can hear of it before it hears of the first's end). */
    @Test
    fun calledAgainAtOnceRings() {
        Shots.samples().use { Shots.guard("ring-again") {
            compose.until("row:Grace Bello")
            for (call in 961L..970L) {
                incoming(call, 2, "Ada Okafor")
                rings(call)
            }
            compose.until("ring-decline")
            compose.onNodeWithTag("ring-decline").performClick()
            gone()
        } }
    }

    /** A call right after one that ended here, and one a few seconds later
     *  (the phone of 2027-01-01: eight), rings aloud as any other. */
    @Test
    fun soonAfterACallItRingsAloud() {
        val audio = checkNotNull(ctx.getSystemService(android.media.AudioManager::class.java))
        val quiet = ArrayList<Long>()
        Shots.samples().use { Shots.guard("ring-aloud") {
            openAda()
            for ((i, after) in listOf(0L, 1_000L, 3_000L, 8_000L).withIndex()) {
                compose.waitUntil(15_000) { com.danvics.hearth.talk.app.OnCall.mayDial.value }
                compose.onNodeWithTag("voice-call").performClick()
                compose.until("call")
                compose.waitUntil(20_000) { Calls.connection.value != null }
                Thread.sleep(2_000)
                compose.onNodeWithTag("call-end").performClick()
                val ended = System.currentTimeMillis()
                while (System.currentTimeMillis() < ended + after) Thread.sleep(50)
                val mode = audio.mode
                incoming(951L + i, 2, "Ada Okafor")
                rings(951L + i)
                val modes = (1..6).map { Thread.sleep(500); audio.mode }
                if (!sounds(withinMs = 2_000)) quiet += after
                keep("after-$after")
                Shots.note("ring", "after-$after: audio mode $mode as it came, then $modes")
                instrumentation.runOnMainSync { Calls.ringStopped(ctx, 951L + i, answered = true) }
                compose.waitUntil(5_000) { Calls.connection.value == null }
            }
        } }
        assertEquals("rang without a sound this long after a call (ms)", emptyList<Long>(), quiet)
    }

    private fun push(call: Long, name: String, room: Long) = assertTrue(
        CallPush.received(
            ctx, JSONObject().put("kind", "call").put("state", "ring").put("room", "$room").put("call", "$call").put("video", "false")
                .put("caller", name).put("name", name).toString(),
        ),
    )

    /** Behind another app the notification rings; Talk opened by its icon
     *  meanwhile shows the call. */
    @Test
    fun behindAnotherAppItRingsAndTalkOpenedShowsIt() {
        Shots.samples().use { Shots.guard("ring-behind") {
            compose.until("row:Grace Bello")
            device.pressHome()
            Thread.sleep(2_000)
            push(941, "Ada Okafor", 2)
            rings(941)
            keep("behind")
            ctx.startActivity(Intent(ctx, TalkActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra("hearth.talk.samples", true))
            compose.untilBack("ring-answer")
            compose.onNodeWithTag("ring-decline").performClick()
            gone()
        } }
    }

    /** With no screen of Talk's at all, a push rings; quiet in do not disturb. */
    @Test
    fun aPushWithNoScreenRings() {
        device.pressHome()
        Thread.sleep(2_000)
        push(942, "Ada Okafor", 2)
        rings(942)
        keep("closed")
        assertTrue("no ringtone", sounds(withinMs = 5_000))
        instrumentation.runOnMainSync { Calls.ringStopped(ctx, 942, answered = true) }
        disturb(false)
        push(943, "Ada Okafor", 2)
        rings(943)
        keep("closed-dnd")
        assertTrue("rings aloud in do not disturb", !sounds())
    }
}
