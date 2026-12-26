package com.danvics.hearth.talk

import android.Manifest
import android.content.Context
import android.content.Intent
import android.os.ParcelFileDescriptor
import android.telecom.Connection
import android.util.Log
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.call.LiveKitEngine
import com.danvics.hearth.talk.model.CallInvite
import com.danvics.hearth.talk.model.CallJoin
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.platform.CallPush
import com.danvics.hearth.talk.platform.Calls
import java.util.concurrent.CopyOnWriteArrayList
import java.util.regex.Pattern
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not part of the suite: the lane's `live` step with HN_ONLY=talk-pair.
 * Hearth Talk and the person at the other end, on a real Hearth and its
 * LiveKit, with two temporary accounts (/data/local/tmp/hearth-live, four
 * lines: the app's user and password, the other's).
 *
 * The other end is a second core in this process with an engine of its own:
 * what it hears (a call coming, a call over, someone in the call) is what
 * the person called would see, so each step asserts both sides. The runner's
 * argument `permissions` says how the phone answers for the microphone and
 * the camera: `asked` (none given beforehand, each allowed as it is asked)
 * or `refused` (never, and Android does not ask).
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveCallPair {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val ctx: Context get() = instrumentation.targetContext
    private val refused = InstrumentationRegistry.getArguments().getString("permissions") == "refused"

    private fun now() = System.currentTimeMillis()

    private fun shell(cmd: String): String {
        val fd = instrumentation.uiAutomation.executeShellCommand(cmd)
        return ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes() }.toString(Charsets.UTF_8)
    }

    private fun note(what: String) {
        Log.i("Callq", what)
        Shots.note("pair", "${now()} $what")
    }

    /** The person at the other end. Kept on the device between the runs:
     *  one phone of theirs, with their Talk's keys. */
    private inner class Other(user: String, pass: String) {
        private val phone = LivePeer("pair-other", user, pass)
        private val scope = phone.scope
        val name = phone.name
        val talk = phone.talk
        /** Calls that rang there, and calls heard over. */
        val rang = CopyOnWriteArrayList<CallInvite>()
        val over = CopyOnWriteArrayList<Long>()
        private var engine: LiveKitEngine? = null
        private var at: CallJoin? = null

        init {
            scope.launch {
                talk.events.collect { e ->
                    when (e) {
                        is TalkEvent.CallIncoming -> { rang += e.invite; note("other: call ${e.invite.callId} rings") }
                        is TalkEvent.CallChanged -> if (!e.active) { over += e.callId; note("other: call ${e.callId} over") }
                        else -> Unit
                    }
                }
            }
        }

        /** The Encrypted chat with the app's account, once its Talk is set up. */
        fun chat(with: String): Long {
            val until = now() + 120_000
            var room: Long? = null
            while (room == null) {
                room = runBlocking {
                    runCatching { talk.openDirect(talk.people(with).first { it.username == with }.userId, false) }
                }.onFailure { note("no chat yet: $it") }.getOrNull()
                check(room != null || now() < until) { "no chat with the app's account" }
                if (room == null) Thread.sleep(3_000)
            }
            return room
        }

        fun say(room: Long, text: String) {
            talk.sendText(room, text, null)
        }

        private suspend fun enter(j: CallJoin) = withContext(Dispatchers.Main) {
            at = j
            engine = LiveKitEngine(ctx).also { it.connect(j, microphone = !refused, video = false) }
            note("other: in call ${j.callId}")
        }

        fun call(room: Long): CallJoin = runBlocking { talk.startCall(room, false).also { enter(it) } }
        fun answer(i: CallInvite) = runBlocking { enter(talk.joinCall(i.roomId, i.callId)) }
        fun decline(i: CallInvite) = runBlocking { talk.declineCall(i.roomId, i.callId) }
        fun callAsync(room: Long) = scope.async { talk.startCall(room, false).also { enter(it) } }
        fun company(): Int = engine?.people?.value?.size ?: 0
        /** Whether the app's camera is seen there. */
        fun sees(): Boolean = engine?.remoteVideo?.value ?: false
        fun callId(): Long? = at?.callId

        fun hangUp() = runBlocking {
            at?.let { talk.hangUpCall(it.callId) }
            leave()
        }

        /** Out of LiveKit, as an app whose call was ended by the other side. */
        fun leave() = runBlocking {
            withContext(Dispatchers.Main) { engine?.leave() }
            engine = null
            at = null
        }
    }

    private fun waitFor(what: String, ms: Long = 20_000, ok: () -> Boolean) {
        val until = now() + ms
        while (!ok()) {
            check(now() < until) { "not within ${ms / 1000} s: $what" }
            pause(100)
        }
        note("ok: $what")
    }

    /** Through the composition's clock where there is one (LiveTalkMatrix). */
    private fun pause(ms: Long) {
        val until = now() + ms
        try {
            compose.waitUntil(ms + 5_000) { now() >= until }
        } catch (_: IllegalStateException) {
            Thread.sleep(maxOf(0L, until - now()))
        }
    }

    private fun onCall() = runCatching { compose.onAllNodesWithTag("call").fetchSemanticsNodes().isNotEmpty() }.getOrDefault(false)
    private fun line() = runCatching {
        compose.onNodeWithTag("call-time").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text)?.joinToString("") { it.text }
    }.getOrNull().orEmpty()
    private fun live() = line().matches(Regex("""\d+:\d\d"""))
    private fun ringing() = Calls.connection.value?.state == Connection.STATE_RINGING

    /** Live for the app: with its microphone on, once allowed; muted, and on
     *  all the same, where it is refused. */
    private fun liveHere() {
        waitFor("the app's call is live", 30_000) { live() }
        waitFor("the other end sees the app in the call") { other.company() == 1 }
        val off = if (refused) "on" else "off"
        compose.waitUntilAtLeastOneExists(hasTestTag("call-mic") and hasStateDescription(off), 10_000)
        assertEquals(refused, ctx.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != android.content.pm.PackageManager.PERMISSION_GRANTED)
    }

    private fun closed() {
        waitFor("the call's screen closed", 10_000) { !onCall() }
        assertEquals("the system still holds the call", null, Calls.connection.value)
    }

    /** The ringing call's button in the notification shade, pressed as a
     *  person presses it: never by the test's own intent. */
    private fun press(word: String) {
        val named = Pattern.compile("(?i)$word")
        Allowing.clear(device)
        fun find() = device.findObject(By.text(named)) ?: device.findObject(By.desc(named))
        var button = find()
        if (button == null) {
            device.openNotification()
            val until = now() + 5_000
            while (button == null && now() < until) {
                Thread.sleep(200)
                button = find()
            }
        }
        Shots.shot("pair-shade-$word")
        checkNotNull(button) { "no $word on the ringing call's notification" }.click()
        note("pressed $word")
    }

    private lateinit var other: Other

    @Test
    fun calls() {
        val (user, pass, userB, passB) = shell("cat /data/local/tmp/hearth-live").lines()
        ServerChoice.choose(ctx, Shots.origin)
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java))
        Shots.guard("pair") {
            compose.waitUntil(60_000) { compose.onAllNodes(hasTestTag("login") or hasTestTag("new-chat-button")).fetchSemanticsNodes().isNotEmpty() }
            if (compose.onAllNodesWithTag("login").fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("login").performTextInput(user)
                compose.onNodeWithTag("password").performTextInput(pass)
                compose.onNodeWithTag("password").performImeAction()
                compose.waitUntilAtLeastOneExists(hasTestTag("new-chat-button"), 90_000)
            }
            other = Other(userB, passB)
            val room = other.chat(user)
            // The new chat's keys reach the app first: a call in the same
            // second is refused (talk_stale_keys, the core's to mend).
            pause(10_000)
            // A chat with nothing said in it is in its maker's list alone.
            other.say(room, "Hello")
            compose.waitUntilAtLeastOneExists(hasTestTag("row:${other.name}"), 60_000)
            compose.onNodeWithTag("row:${other.name}").performClick()
            compose.until("voice-call")
            val button = compose.onNodeWithTag("voice-call").fetchSemanticsNode().boundsInWindow.center

            note("1. the app calls, the other answers, the app hangs up; a touch after")
            compose.onNodeWithTag("voice-call").performClick()
            // Drawn only while the test waits on it (CallPermissionsTest).
            runCatching { compose.until("call") }
            if (!refused) Allowing.allowAll(device)
            waitFor("it rings there") { other.rang.size == 1 }
            other.answer(other.rang[0])
            liveHere()
            pause(5_000)
            val first = other.rang[0].callId
            Allowing.clear(device)
            compose.onNodeWithTag("call-end").performClick()
            waitFor("the other end hears it is over", 5_000) { first in other.over }
            waitFor("the call's screen closed", 5_000) { !onCall() }
            repeat(10) {
                device.click(button.x.toInt(), button.y.toInt())
                pause(400)
            }
            other.leave()
            val until = now() + 10_000
            while (now() < until) {
                assertEquals("the other end was called again", 1, other.rang.size)
                assertTrue("a call started by itself", !onCall() && Calls.connection.value == null)
                pause(250)
            }

            note("2. the other calls, the app answers on the notification, the other hangs up")
            other.call(room)
            waitFor("it rings here") { ringing() }
            press("answer")
            waitFor("the call opens") { onCall() }
            liveHere()
            other.hangUp()
            waitFor("Call ended", 5_000) { line() == "Call ended" }
            closed()

            note("3. the other calls again at once; the app declines")
            val third = other.call(room).callId
            waitFor("it rings here") { ringing() }
            press("decline")
            waitFor("the other end hears it was declined", 5_000) { third in other.over }
            assertEquals(null, Calls.connection.value)
            other.leave()
            // The shade away, where Decline was pressed in it (Back would
            // leave the chat where it was not).
            shell("cmd statusbar collapse")
            pause(1_000)

            note("4. the other calls and gives up")
            other.call(room)
            waitFor("it rings here") { ringing() }
            pause(3_000)
            other.hangUp()
            waitFor("the ring stops", 5_000) { Calls.connection.value == null }

            note("5. the app calls, the other declines")
            waitFor("the chat", 10_000) { compose.onAllNodesWithTag("voice-call").fetchSemanticsNodes().isNotEmpty() }
            val before = other.rang.size
            compose.onNodeWithTag("voice-call").performClick()
            waitFor("it rings there") { other.rang.size == before + 1 }
            other.decline(other.rang.last())
            waitFor("Call ended", 5_000) { line() == "Call ended" }
            closed()
            pause(3_000)

            note("6. both call at the same moment")
            val both = other.callAsync(room)
            compose.onNodeWithTag("voice-call").performClick()
            val theirs = runBlocking { both.await() }
            waitFor("one call for both", 30_000) { live() && other.company() == 1 }
            assertEquals(theirs.callId, other.callId())
            pause(4_000)
            assertTrue("no ring over it", !ringing())
            compose.onNodeWithTag("call-end").performClick()
            waitFor("the other end hears it is over", 5_000) { theirs.callId in other.over }
            other.leave()
            closed()
        }
    }

    /**
     * The video Google Play's declaration of Talk's foreground service names:
     * a video call that goes on, microphone and camera, behind another app,
     * with its notification, and ends as the person hangs up. Recorded on the
     * device from the chat on (/sdcard/Movies/talk-film.mp4); that Android
     * leaves Talk the camera meanwhile is asserted.
     */
    @Test
    fun film() {
        val (user, pass, userB, passB) = shell("cat /data/local/tmp/hearth-live").lines()
        for (p in listOf("RECORD_AUDIO", "CAMERA", "POST_NOTIFICATIONS")) shell("pm grant ${ctx.packageName} android.permission.$p")
        ServerChoice.choose(ctx, Shots.origin)
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java))
        Shots.guard("film") {
            compose.waitUntil(60_000) { compose.onAllNodes(hasTestTag("login") or hasTestTag("new-chat-button")).fetchSemanticsNodes().isNotEmpty() }
            if (compose.onAllNodesWithTag("login").fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("login").performTextInput(user)
                compose.onNodeWithTag("password").performTextInput(pass)
                compose.onNodeWithTag("password").performImeAction()
                compose.waitUntilAtLeastOneExists(hasTestTag("new-chat-button"), 90_000)
            }
            other = Other(userB, passB)
            val room = other.chat(user)
            pause(10_000)
            other.say(room, "Hello, are you free for a video call?")
            compose.waitUntilAtLeastOneExists(hasTestTag("row:${other.name}"), 60_000)
            compose.onNodeWithTag("row:${other.name}").performClick()
            compose.until("video-call")
            Allowing.clear(device)
            pause(3_000)

            shell("mkdir -p /sdcard/Movies")
            val film = Thread { shell("screenrecord --time-limit 75 --bit-rate 3000000 /sdcard/Movies/talk-film.mp4") }
            film.start()
            pause(3_000)
            compose.onNodeWithTag("video-call").performClick()
            runCatching { compose.until("call") }
            waitFor("it rings there") { other.rang.size == 1 }
            other.answer(other.rang[0])
            waitFor("the app's call is live", 30_000) { live() }
            compose.until("self-view")
            waitFor("the other end sees the camera", 30_000) { other.sees() }
            pause(6_000)

            device.pressHome()
            Thread.sleep(6_000)
            Shots.shot("film-home")
            device.openNotification()
            Thread.sleep(6_000)
            Shots.shot("film-shade")
            assertTrue("the camera stopped behind another app", other.sees())
            // Not by what the other end receives: it draws no picture, and
            // LiveKit sends none that nobody looks at.
            val held = shell("dumpsys media.camera").substringAfter("Active Camera Clients").substringBefore("Allowed user IDs")
            note("camera behind another app: ${held.trim().take(300)}")
            assertTrue("Android took the camera behind another app", ctx.packageName in held)

            shell("cmd statusbar collapse")
            Thread.sleep(1_000)
            ctx.startActivity(ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)!!.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            waitFor("the call is back", 15_000) { onCall() && live() }
            pause(5_000)
            Shots.shot("film-back")
            compose.onNodeWithTag("call-end").performClick()
            waitFor("the call's screen closed", 10_000) { !onCall() }
            other.leave()
            pause(3_000)
            film.join(90_000)
        }
    }

    /**
     * Talk not open: this run starts no screen of it. The call comes as
     * Firebase hands Hearth's push over; Decline on the notification reaches
     * the caller, and a call answered on a headset is joined.
     */
    @Test
    fun withTalkClosed() {
        val (user, _, userB, passB) = shell("cat /data/local/tmp/hearth-live").lines()
        other = Other(userB, passB)
        val room = other.chat(user)
        fun push(call: Long) = CallPush.received(
            ctx, JSONObject().put("kind", "call").put("state", "ring").put("room", "$room").put("call", "$call").put("video", "false").put("caller", other.name).put("name", other.name).toString(),
        )
        try {
            note("closed: declined")
            val declined = other.call(room).callId
            assertTrue("no call push", push(declined))
            waitFor("it rings here") { ringing() }
            press("decline")
            waitFor("the caller hears it was declined", 15_000) { declined in other.over }
            other.leave()

            note("closed: answered on a headset")
            val answered = other.call(room).callId
            push(answered)
            waitFor("it rings here") { ringing() }
            val c = checkNotNull(Calls.connection.value)
            instrumentation.runOnMainSync { c.onAnswer() }
            waitFor("the caller sees the app in the call", 30_000) { other.company() == 1 }
            assertEquals(Connection.STATE_ACTIVE, c.state)
            instrumentation.runOnMainSync { c.onDisconnect() }
            waitFor("the caller hears it is over", 10_000) { answered in other.over }
            other.leave()
            waitFor("nothing is left", 10_000) {
                Calls.connection.value == null && checkNotNull(ctx.getSystemService(android.app.NotificationManager::class.java)).activeNotifications.none { it.id == Calls.ONGOING_ID }
            }
        } catch (e: Throwable) {
            runCatching { Shots.shot("fail-pair-closed") }
            throw e
        }
    }
}
