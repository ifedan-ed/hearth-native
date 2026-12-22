package com.danvics.hearth.talk

import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.ParcelFileDescriptor
import android.telecom.Connection
import android.util.Log
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.platform.Calls
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not part of the suite: Hearth Talk's live check on Android (the lane's
 * `live` step with HN_ONLY=talk-call), against a real Hearth (runner
 * argument hearthOrigin) with a temporary account read from
 * /data/local/tmp/hearth-live (user and password; the lane removes it
 * after) and the plan from /data/local/tmp/hearth-plan
 * (ci/talk-live/plan.py: the scenarios, their times, the other clients).
 * The others are the web (Hearth's web/golive/talk-matrix.spec.ts) and the
 * iPhone app (TalkLiveTests), run beside this on their own machines; they
 * all meet on the plan's clock.
 *
 * This client is "android" in the plan. It signs in, makes the chats the
 * plan gives it (an Encrypted direct chat, tried again until the other's
 * Talk is set up), waits for T0, then does its steps of each scenario at
 * their times. While a call lasts its line is read every half second
 * (Reconnecting, Call ended) and the debug build's figures come from the
 * log (LiveKitEngine's HearthCall lines, every two seconds). Each
 * scenario ends in one "callq" JSON line (files/shots/callq-*.txt and
 * the log tag Callq): its events with their times, the Reconnecting
 * episodes, the sound and pictures both ways, the time to join and to
 * hear the call end; ci/talk-live/report.py joins them with the others'.
 * A step that fails is recorded and the scenario goes on; the test fails
 * at the end naming every failed step.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveTalkMatrix {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val ctx: Context get() = instrumentation.targetContext
    private val me = "android"
    private lateinit var plan: JSONObject
    private val failures = ArrayList<String>()

    private fun shell(cmd: String): String {
        val fd = instrumentation.uiAutomation.executeShellCommand(cmd)
        return ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes() }.toString(Charsets.UTF_8)
    }

    private fun now() = System.currentTimeMillis()

    private fun validated(): Boolean {
        val net = checkNotNull(ctx.getSystemService(ConnectivityManager::class.java))
        return net.getNetworkCapabilities(net.activeNetwork)?.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) == true
    }

    private fun notifications() = checkNotNull(ctx.getSystemService(NotificationManager::class.java)).activeNotifications

    private fun chatNotifications(name: String) = notifications().filter {
        it.notification.category == Notification.CATEGORY_MESSAGE &&
            it.notification.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString() == name
    }

    /**
     * Waits [ms] through the composition's clock: under the test rule the
     * app's composition runs on a test dispatcher whose time moves only
     * while the test waits on it, so a plain sleep held the app's own
     * timers (the call screen's "Call ended" moment never ran out: run of
     * 2026-12-16). With no composition on the screen (the app behind)
     * there is nothing of it to run, and the time is slept.
     */
    private fun pause(ms: Long) {
        val until = now() + ms
        try {
            compose.waitUntil(ms + 5_000) { now() >= until }
        } catch (_: IllegalStateException) {
            Thread.sleep(maxOf(0L, until - now()))
        }
    }

    /** A chat's title here: the other's display name, or the group's. */
    private fun title(chat: String): String =
        if (chat == "group") plan.getString("group") else plan.getJSONObject("names").getString(chat)

    private fun tagStarts(prefix: String) = SemanticsMatcher("tag starts $prefix") {
        it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith(prefix) == true
    }

    /** Whether a node is on the screen now (false with the app behind:
     *  no composition to ask). */
    private fun exists(tag: String) = runCatching { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }.getOrDefault(false)

    private fun tags(prefix: String): List<String> = runCatching {
        compose.onAllNodes(tagStarts(prefix), useUnmergedTree = true).fetchSemanticsNodes()
            .mapNotNull { it.config.getOrNull(SemanticsProperties.TestTag) }
    }.getOrDefault(emptyList())

    /** The call's line as drawn (the time, Calling, Reconnecting, Call ended), or null with no call screen. */
    private fun line(): String? = runCatching {
        compose.onNodeWithTag("call-time").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text)?.joinToString("") { it.text }
    }.getOrNull()

    /** What fills the call screen: "Shared screen", "Camera", or "" (their photo). */
    private fun shown(): String = runCatching {
        compose.onNodeWithTag("call-remote", useUnmergedTree = true).fetchSemanticsNode()
            .config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString("") ?: ""
    }.getOrDefault("")

    private fun live(l: String?) = l?.matches(Regex("""\d+:\d\d(:\d\d)?""")) == true

    @Test
    fun matrix() {
        plan = JSONObject(shell("cat /data/local/tmp/hearth-plan"))
        val scenarios = plan.getJSONArray("scenarios")
        assertTrue("no Android steps in the plan", (0 until scenarios.length()).any { i ->
            val s = scenarios.getJSONObject(i)
            !s.optBoolean("after") && steps(s).any { it.getString("who") == me }
        })
        val (user, pass) = shell("cat /data/local/tmp/hearth-live").lines()
        val pkg = ctx.packageName
        // The notifications, for the message scenarios; the microphone and the
        // camera are asked for by the calls themselves, as on a person's
        // phone, and allowed as they are asked ([allow]).
        shell("pm grant $pkg android.permission.POST_NOTIFICATIONS")
        ctx.getSharedPreferences("server", Context.MODE_PRIVATE).edit().clear().commit()
        ServerChoice.choose(ctx, Shots.origin)
        try {
            // Not closed by use: the app sent to the background and brought
            // back by the launcher leaves the scenario's own activity in a
            // state its close() cannot read, which would hide the steps'
            // results (run of 2026-12-16).
            val scenario = ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java))
            Shots.guard("matrix") {
                signIn(user, pass)
                makeChats()
                val t0 = startTime()
                emit(JSONObject().put("actor", me).put("event", "ready").put("t", now()).put("waitS", (t0 - now()) / 1000))
                for (i in 0 until scenarios.length()) {
                    val s = scenarios.getJSONObject(i)
                    val mine = steps(s).filter { it.getString("who") == me }
                    // The closed app's scenarios run after this test (fromNotification).
                    if (mine.isNotEmpty() && !s.optBoolean("after")) runScenario(s, mine, t0 + s.getLong("at") * 1000)
                }
            }
            runCatching { scenario.close() }
        } finally {
            // The server and the session stay: the closed app's scenario
            // (fromNotification) opens it again from a notification.
            shell("cmd connectivity airplane-mode disable")
        }
        assertTrue("failed steps:\n" + failures.joinToString("\n"), failures.isEmpty())
    }

    /**
     * The closed app's scenarios ("after" in the plan), run by the lane
     * once [matrix] ended and took the app's process with it, and once
     * the lane saw the chat's notification come while the app was closed:
     * its tap starts the app on the chat, which shows the message.
     */
    /** Where the T0 this client chose is kept (beside the shots), for
     *  [fromNotification] and the lane. */
    private val t0File get() = java.io.File(ctx.getExternalFilesDir("shots"), "t0.txt")

    /**
     * The plan's T0 in milliseconds. A plan with T0 0 starts when every
     * client is ready (each gets its machine when it does): this one says
     * "callq ready <tag>" in its chat with the web, and the web, once every
     * app said so, answers "callq start <tag> <seconds>" (up to ten hours).
     */
    private fun startTime(): Long {
        val planned = plan.getLong("t0")
        if (planned != 0L) {
            t0File.writeText("$planned")
            return planned * 1000
        }
        val tag = plan.getString("tag")
        val r = Run("start", now(), now() + 60_000)
        r.openChat("web")
        compose.onNodeWithTag("field").performTextInput("callq ready $tag")
        Shots.send(compose)
        val start = Regex("""callq start $tag (\d{10})""")
        compose.waitUntil(36_000_000) {
            compose.onAllNodes(hasText("callq start $tag", substring = true)).fetchSemanticsNodes().isNotEmpty()
        }
        val said = compose.onAllNodes(hasText("callq start $tag", substring = true)).fetchSemanticsNodes()
            .flatMap { it.config.getOrNull(SemanticsProperties.Text).orEmpty() }.joinToString(" ") { it.text }
        val t0 = start.find(said)?.groupValues?.get(1)?.toLong() ?: error("no start in \"$said\"")
        t0File.writeText("$t0")
        toList()
        return t0 * 1000
    }

    @Test
    fun fromNotification() {
        plan = JSONObject(shell("cat /data/local/tmp/hearth-plan"))
        val t0 = (plan.getLong("t0").takeIf { it != 0L } ?: t0File.readText().trim().toLong()) * 1000
        val scenarios = plan.getJSONArray("scenarios")
        var ran = false
        for (i in 0 until scenarios.length()) {
            val s = scenarios.getJSONObject(i)
            val mine = steps(s).filter { it.getString("who") == me && it.getString("do") != "close" }
            if (mine.isNotEmpty() && s.optBoolean("after")) {
                ran = true
                runScenario(s, mine, t0 + s.getLong("at") * 1000)
            }
        }
        assertTrue("no closed-app steps in the plan", ran)
        assertTrue("failed steps:\n" + failures.joinToString("\n"), failures.isEmpty())
    }

    /** The system's question for the microphone, then the camera, allowed.
     *  Once each: the next calls find them held. */
    private fun allow() {
        val missing = listOf("RECORD_AUDIO", "CAMERA").any {
            ctx.checkSelfPermission("android.permission.$it") != android.content.pm.PackageManager.PERMISSION_GRANTED
        }
        if (missing) Allowing.allowAll(device, 3_000)
    }

    private fun steps(s: JSONObject): List<JSONObject> {
        val a: JSONArray = s.getJSONArray("steps")
        return (0 until a.length()).map(a::getJSONObject).sortedBy { it.getInt("at") }
    }

    private fun signIn(user: String, pass: String) {
        compose.until("login")
        compose.onNodeWithTag("login").performTextInput(user)
        compose.onNodeWithTag("password").performTextInput(pass)
        compose.onNodeWithTag("password").performImeAction()
        compose.waitUntilAtLeastOneExists(hasTestTag("new-chat-button"), 90_000)
    }

    /** The direct chats this client makes: New chat, the person, until the
     *  chat opens (their Talk is set up once their client opened it). */
    private fun makeChats() {
        val chats = plan.getJSONArray("chats")
        for (i in 0 until chats.length()) {
            val c = chats.getJSONObject(i)
            if (c.getString("by") != me || c.has("name")) continue
            val name = title(c.getJSONArray("with").getString(0))
            val until = now() + 36_000_000
            // A chat made before (an earlier run) comes with the list's
            // first sync: waited for before making it again.
            runCatching { compose.waitUntilAtLeastOneExists(hasTestTag("row:$name"), 30_000) }
            while (true) {
                toList()
                if (exists("row:$name")) break
                compose.onNodeWithTag("new-chat-button").performClick()
                compose.until("people-search")
                compose.onNodeWithTag("people-search").performTextClearance()
                compose.onNodeWithTag("people-search").performTextInput(name)
                val found = runCatching { compose.waitUntilAtLeastOneExists(hasTestTag("person:$name"), 20_000) }.isSuccess
                if (found) compose.onNodeWithTag("person:$name").performClick()
                if (found && runCatching { compose.waitUntilAtLeastOneExists(hasTestTag("voice-call"), 20_000) }.isSuccess) break
                check(now() < until) { "no chat with $name in ten hours" }
                pause(15_000)
            }
            emit(JSONObject().put("actor", me).put("event", "chat").put("with", name).put("t", now()))
            toList()
        }
    }

    /** Back to the chat list. */
    private fun toList() {
        repeat(6) {
            // The app in front first (a step may have left the shade, Recents
            // or the home screen), then back until the list shows; a back
            // only once the list has had its moment, so one never leaves
            // the app from the list itself.
            if (device.currentPackageName != ctx.packageName) back()
            if (runCatching { compose.waitUntilAtLeastOneExists(hasTestTag("new-chat-button"), 3_000) }.isSuccess) return
            device.pressBack()
            pause(500)
        }
        compose.waitUntilAtLeastOneExists(hasTestTag("new-chat-button"), 10_000)
    }

    /** One scenario: its run in a loop of half-second ticks until its end. */
    private inner class Run(val id: String, val start: Long, val end: Long, scenario: JSONObject? = null) {
        private val actions = scenario?.let { steps(it) }.orEmpty()
        private fun at(action: String) = start + actions.first { it.getString("do") == action }.getLong("at") * 1000
        private val peers = actions.filter { it.getString("do") in setOf("call", "answer") && it.getString("who") != me }
            .map { title(it.getString("who")) }.sorted()
        private val notice = actions.singleOrNull { it.getString("who") == me && it.getString("do") == "tapNotification" }
        private val closed = scenario?.optBoolean("after") == true
        private val laneAt = if (closed) runCatching {
            java.io.File(ctx.getExternalFilesDir("shots"), "notified-at.txt").readText().trim().toLong()
        }.getOrDefault(0L) else 0L
        private var openedAt = 0L
        private val together = ArrayList<Long>()
        private val recovery = JSONObject()
        private var lastLiveAt = 0L
        private var lostAt = 0L
        private var reconnectingAt = 0L
        private var netOffAt = 0L
        private var netOnAt = 0L
        private var validatedAt = 0L
        private var resumedAt = 0L
        private var foregroundAt = 0L
        private var foregroundLiveAt = 0L
        val events = JSONArray()
        val lines = ArrayList<Pair<Long, String>>()
        val shownWhile = ArrayList<Pair<Long, String>>()
        var away = false
        var chatOpen: String? = null
        var seen = HashSet<String>()
        var answerTapped = 0L
        var joinMs = -1L
        var endedSeenAt = 0L

        fun event(what: String, extra: JSONObject.() -> Unit = {}) {
            events.put(JSONObject().put("t", now()).put("what", what).apply(extra))
        }

        fun fail(step: String, why: String) {
            event("failed") { put("step", step).put("why", why) }
            failures += "$id: $step: $why"
        }

        // A live clock needs only one other person. In a group demand the
        // two expected people in the grid, both in this same reading.
        private fun allHere() = peers.size < 2 || runCatching {
            compose.onAllNodes(tagStarts("call-tile-"), useUnmergedTree = true).fetchSemanticsNodes()
                .map { it.config.getOrNull(SemanticsProperties.ContentDescription)?.singleOrNull().orEmpty() }
                .sorted() == peers
        }.getOrDefault(false)

        // The schedule still limits delivery. The second instrumentation
        // starts after the lane has observed it. The content check starts
        // when the tap has actually opened a chat.
        fun due(name: String, scheduled: Long) = when {
            closed && name == "tapNotification" -> laneAt
            notice != null && name == "waitText" && scheduled == at("tapNotification") -> openedAt
            else -> scheduled
        }

        /** One reading of the call screen, as the person would see it. */
        fun tick() {
            if (away) return
            if (netOffAt != 0L && netOnAt == 0L && lostAt == 0L && !validated()) lostAt = now()
            if (netOnAt != 0L && validatedAt == 0L && validated()) validatedAt = now()
            val l = line()
            if (l != null) {
                val t = now()
                lines += t to l
                if (netOffAt > 0 && netOnAt == 0L && reconnectingAt == 0L && "Reconnecting" in l) reconnectingAt = t
                if (answerTapped > 0 && live(l) && allHere()) {
                    if (joinMs < 0) {
                        joinMs = t - answerTapped
                        event("live")
                    }
                    lastLiveAt = t
                    if (peers.size == 2) together += t
                    if (netOnAt > 0 && resumedAt == 0L) resumedAt = t
                    if (foregroundAt > 0 && foregroundLiveAt == 0L) foregroundLiveAt = t
                }
                if (endedSeenAt == 0L && l == "Call ended") endedSeenAt = t
                val showing = shown()
                // The first moment of each picture, kept as a screenshot
                // (what the person saw: the camera, the shared screen).
                if (showing.isNotEmpty() && shownWhile.none { it.second == showing }) {
                    runCatching { Shots.shot("$id-${showing.lowercase().replace(' ', '-')}") }
                }
                shownWhile += now() to showing
            }
        }

        fun waitTick(ms: Long) {
            val until = now() + ms
            while (now() < until) {
                tick()
                pause(minOf(500L, maxOf(1L, until - now())))
            }
        }

        fun openChat(chat: String) {
            val name = title(chat)
            if (chatOpen == name && exists("field")) return
            toList()
            compose.waitUntilAtLeastOneExists(hasTestTag("row:$name"), 120_000)
            compose.onNodeWithTag("row:$name").performClick()
            compose.until("field")
            chatOpen = name
            pause(1500)
            seen += tags("picture:") + tags("play:")
        }

        /** A message's node by its words (inside the bubble's merged node). */
        fun message(text: String, timeout: Long = 90_000): SemanticsNodeInteraction {
            compose.waitUntilAtLeastOneExists(hasText(text, substring = true), timeout)
            return compose.onAllNodes(hasText(text, substring = true)).let { all ->
                all[all.fetchSemanticsNodes().size - 1]
            }
        }

        fun newTag(prefix: String, timeout: Long): String {
            val until = now() + timeout
            while (now() < until) {
                val fresh = tags(prefix).firstOrNull { it !in seen }
                if (fresh != null) {
                    seen += fresh
                    return fresh
                }
                waitTick(500)
            }
            error("no new $prefix in ${timeout / 1000} s")
        }

        fun step(s: JSONObject) {
            val chat = s.optString("chat")
            when (val d = s.getString("do")) {
                "call" -> {
                    openChat(chat)
                    compose.onNodeWithTag(if (s.optBoolean("video")) "video-call" else "voice-call").performClick()
                    event("tapped")
                    runCatching { compose.waitUntilAtLeastOneExists(hasTestTag("call"), 30_000) }
                    allow()
                    compose.untilBack("call")
                    answerTapped = now()
                    chatOpen = null
                }
                "answer" -> {
                    val until = minOf(end, now() + 120_000)
                    while (Calls.connection.value?.state != Connection.STATE_RINGING) {
                        check(now() < until) { "no ring" }
                        pause(200)
                    }
                    event("ringing")
                    // The call's notification (heads-up, or in the shade): its Answer.
                    val word = java.util.regex.Pattern.compile("(?i)answer")
                    // Its words or, for an icon button (Talk's own incoming
                    // screen), its description; a few seconds each, so that
                    // a fallback still answers while the call rings and
                    // before the plan's next step (a network drop at 30 s
                    // had met a fallback answer made at 30 s).
                    fun find() = device.wait(Until.findObject(By.text(word)), 3_000)
                        ?: device.findObject(By.desc(word))
                    var answer = find()
                    if (answer == null) {
                        device.openNotification()
                        answer = find()
                    }
                    event("answerShown") { put("found", answer != null) }
                    // Never by an intent of the test's own: a ring whose
                    // Answer a person cannot find is a failure.
                    checkNotNull(answer) { "no Answer on the ringing call's notification" }.click()
                    answerTapped = now()
                    event("answered")
                    runCatching { compose.waitUntilAtLeastOneExists(hasTestTag("call"), 30_000) }
                    allow()
                    compose.untilBack("call")
                    chatOpen = null
                }
                "mute", "unmute" -> compose.onNodeWithTag("call-mic").performClick()
                "cameraOn", "cameraOff" -> { compose.onNodeWithTag("call-camera").performClick(); allow() }
                "flip" -> compose.onNodeWithTag("self-view").performClick()
                "netOff" -> {
                    if (lastLiveAt < now() - 3_000 || !validated()) fail(d, "no live call on a validated network before the drop")
                    netOffAt = now()
                    shell("cmd connectivity airplane-mode enable")
                }
                "netOn" -> {
                    netOnAt = now()
                    shell("cmd connectivity airplane-mode disable")
                }
                "background" -> {
                    notice?.let {
                        if (chatNotifications(title(it.getString("chat"))).isNotEmpty()) fail(d, "stale chat notification before send")
                    }
                    device.pressHome()
                    away = true
                    if (notice != null) {
                        pause(1_000)
                        check(device.currentPackageName != ctx.packageName) { "Talk still in front" }
                    }
                }
                "foreground" -> {
                    back()
                    away = false
                    foregroundAt = now()
                    waitTick(1500)
                    check(device.currentPackageName == ctx.packageName) { "not back in front: ${device.currentPackageName}" }
                }
                "hangup", "endAll" -> {
                    if (lastLiveAt < now() - 3_000 || endedSeenAt > 0) fail(d, "call stopped before hang-up")
                    event("endPressed")
                    compose.onNodeWithTag(if (d == "hangup") "call-end" else "call-end-all").performClick()
                    val until = minOf(end, now() + 45_000)
                    while (exists("call")) {
                        check(now() < until) { "still in call after hang-up" }
                        waitTick(100)
                    }
                    event("closed")
                    // An ended call places no other (22 December: 1.4 s after
                    // End the same person was called again).
                    val quiet = minOf(end, now() + 10_000)
                    while (now() < quiet) {
                        check(!exists("call") && Calls.connection.value == null) { "a call started by itself after End" }
                        pause(250)
                    }
                    event("quiet")
                }
                "expectEnded" -> {
                    val planned = at("expectEnded")
                    val until = minOf(end, now() + 45_000)
                    while (exists("call")) {
                        check(now() < until) { "the call did not end: ${lines.takeLast(3)}" }
                        tick()
                        pause(100)
                    }
                    event("closed")
                    check(endedSeenAt > 0) { "closed without Call ended: ${lines.takeLast(3)}" }
                    check(endedSeenAt >= planned - 500 && lastLiveAt >= planned - 3_000) { "call stopped before scheduled hang-up" }
                }
                "send" -> {
                    openChat(chat)
                    s.optString("reply").takeIf { it.isNotEmpty() }?.let { r ->
                        message(r).performTouchInput { longClick() }
                        compose.until("action-reply")
                        compose.onNodeWithTag("action-reply").performClick()
                        compose.until("reply-bar")
                    }
                    compose.onNodeWithTag("field").performTextInput(s.getString("text"))
                    if (s.optBoolean("preview")) {
                        compose.until("preview-strip")
                        event("preview")
                    }
                    Shots.send(compose)
                    event("sent") { put("text", s.getString("text")) }
                }
                "edit" -> {
                    openChat(chat)
                    message(s.getString("text")).performTouchInput { longClick() }
                    compose.until("action-edit")
                    compose.onNodeWithTag("action-edit").performClick()
                    compose.until("edit-bar")
                    compose.onNodeWithTag("field").performTextClearance()
                    compose.onNodeWithTag("field").performTextInput(s.getString("to"))
                    Shots.send(compose)
                    event("edited")
                }
                "waitText" -> {
                    if (notice != null && s.getLong("at") == notice.getLong("at")) {
                        // Never repair a wrong notification target by
                        // navigating to the intended chat ourselves.
                        check(openedAt > 0 && now() < end) { "notification did not open a chat in time" }
                        message(s.getString("text"), minOf(90_000L, end - now())).assertIsDisplayed()
                    } else {
                        openChat(chat)
                        message(s.getString("text")).assertIsDisplayed()
                    }
                    event("arrived") { put("text", s.getString("text")) }
                    if (s.optBoolean("preview")) {
                        newTag("linkcard:", 60_000)
                        event("preview")
                    }
                }
                "sticker", "gif" -> {
                    openChat(chat)
                    compose.onNodeWithTag("stickers").performClick()
                    compose.until("picker")
                    val tab = if (d == "gif") "Gifs" else "Stickers"
                    if (exists("picker-tab:$tab")) compose.onNodeWithTag("picker-tab:$tab").performClick()
                    val item = if (d == "gif") "picker-gif:" else "picker-sticker:"
                    compose.waitUntilAtLeastOneExists(tagStarts(item), 30_000)
                    compose.onAllNodes(tagStarts(item))[0].performClick()
                    event("sent")
                    pause(1000)
                    seen += tags("picture:")
                }
                "waitPicture" -> {
                    openChat(chat)
                    newTag("picture:", 90_000)
                    event("arrived")
                }
                "voice" -> {
                    openChat(chat)
                    // The first hold only asks, where no call asked before.
                    if (ctx.checkSelfPermission("android.permission.RECORD_AUDIO") != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                        compose.onNodeWithTag("mic").performTouchInput { down(center); up() }
                        allow()
                    }
                    compose.onNodeWithTag("mic").performTouchInput {
                        down(center)
                        advanceEventTime(600)
                        moveBy(Offset(0f, -300f), 400)
                        advanceEventTime(400)
                        up()
                    }
                    compose.until("locked")
                    pause(3_000)
                    compose.onNodeWithTag("send-voice").performClick()
                    event("sent")
                    pause(1000)
                    seen += tags("play:")
                }
                "waitVoice" -> {
                    openChat(chat)
                    newTag("play:", 90_000)
                    event("arrived")
                }
                "transcribe" -> {
                    openChat(chat)
                    val key = tags("transcribe:").lastOrNull()?.removePrefix("transcribe:") ?: error("no Transcribe on a voice note")
                    compose.onNodeWithTag("transcribe:$key", useUnmergedTree = true).performClick()
                    // The device's recogniser has a minute (OnDeviceSpeech's
                    // limit), then "No words heard" shows.
                    val until = now() + 90_000
                    var words: String? = null
                    while (words == null) {
                        check(now() < until) { "no words for $key in 90 s" }
                        words = runCatching {
                            compose.onNodeWithTag("transcript:$key", useUnmergedTree = true).fetchSemanticsNode()
                                .config.getOrNull(SemanticsProperties.Text)?.joinToString("") { it.text }
                        }.getOrNull()?.takeIf { it.isNotBlank() }
                        pause(500)
                    }
                    event("transcript") { put("words", words) }
                }
                "waitRead" -> {
                    openChat(chat)
                    val text = s.getString("text")
                    val bubble = tagStarts("bubble:") and hasAnyDescendant(hasText(text, substring = true))
                    compose.waitUntil(90_000) {
                        // Resolve on each poll in case a pending send was
                        // replaced by its confirmed bubble.
                        val node = compose.onAllNodes(bubble, useUnmergedTree = true).fetchSemanticsNodes().singleOrNull()
                        val key = node?.config?.getOrNull(SemanticsProperties.TestTag)?.removePrefix("bubble:")
                        key != null && compose.onAllNodes(hasTestTag("meta:$key"), useUnmergedTree = true)
                            .fetchSemanticsNodes().singleOrNull()?.config?.getOrNull(SemanticsProperties.StateDescription) == "Read"
                    }
                    compose.onNode(bubble, useUnmergedTree = true).assertIsDisplayed()
                    event("read")
                }
                "tapNotification" -> tapNotification(title(chat))
                "close" -> Unit
                else -> error("unknown step $d")
            }
        }

        private fun tapNotification(name: String) {
            val scheduled = at("tapNotification")
            val deliverBy = scheduled + 60_000
            if (closed) check(laneAt in (scheduled - 500)..deliverBy) { "missing or late closed-app notification" }
            val foundBy = if (closed) laneAt + 30_000 else deliverBy
            var matches = chatNotifications(name)
            while (matches.isEmpty() && now() < foundBy) {
                pause(150)
                matches = chatNotifications(name)
            }
            val posted = matches.singleOrNull() ?: error("expected one notification for this chat")
            check(posted.postTime in (scheduled - 500)..deliverBy) { "stale or late notification" }
            check(!closed || posted.postTime <= laneAt + 500) { "notification replaced after lane observation" }
            check(posted.notification.extras.getCharSequence(Notification.EXTRA_TEXT)?.toString() == "New message") {
                "expected private direct-message wording"
            }
            event("notified") { put("postedAt", posted.postTime) }
            val tapBy = minOf(end, (if (closed) laneAt else posted.postTime) + 30_000)
            check(device.openNotification()) { "could not open the notification shade" }
            val wording = device.wait(Until.hasObject(By.text("New message")), maxOf(1L, tapBy - now()))
            val shown = device.wait(Until.findObject(By.text(name)), maxOf(1L, tapBy - now()))
            Shots.shot("$id-notification")
            check(wording == true && shown != null && now() <= tapBy) { "chat absent from the shade or late to tap" }
            check(chatNotifications(name).singleOrNull()?.postTime == posted.postTime) { "notification changed before tap" }
            event("noticeTapped")
            shown.click()
            away = false
            chatOpen = null
            compose.waitUntilAtLeastOneExists(hasTestTag("field"), 30_000)
            openedAt = now()
            event("opened")
        }

        fun summary(): JSONObject {
            // Reconnecting: each time the line turns to it, and for how long.
            var times = 0
            var secs = 0L
            var was: Long? = null
            for ((t, l) in lines) {
                val on = "Reconnecting" in l
                if (on && was == null) {
                    times++
                    was = t
                }
                if (!on && was != null) {
                    secs += t - was
                    was = null
                }
            }
            // A disappearance while reconnecting is still an interval.
            if (was != null) secs += (minOf(now(), end) - was).coerceAtLeast(0)
            val figs = figures()
            if (peers.size == 2 && together.size < 3) fail("group", "no sustained three-person call")
            return JSONObject().put("actor", me).put("scenario", id).put("events", events)
                .put("plannedAt", start).put("lastLiveAt", lastLiveAt).put("together", JSONArray(together))
                .put("recovery", recovery)
                .put("joinMs", joinMs).put("endedSeenAt", endedSeenAt)
                .put("reconnecting", JSONObject().put("times", times).put("ms", secs).put("unfinished", was != null))
                .put("lines", JSONArray(changes()))
                .put("shown", JSONArray(shownWhile.map { it.second }.distinct()))
                .put("figures", figs)
        }

        /** How the call's line went: each change with its time from the
         *  scenario's start (seconds), the running clock as one "live". */
        fun changes(): List<String> {
            val out = ArrayList<String>()
            var last = ""
            for ((t, l) in lines) {
                val said = if (live(l)) "live" else l
                if (said != last) out += "+${(t - start) / 100 / 10.0}s $said"
                last = said
            }
            return out.take(40)
        }

        /** The debug build's HearthCall lines of this scenario as rates. */
        fun figures(): JSONObject {
            // This scenario's lines alone (the log is kept whole, for the lane).
            val rx = Regex("""^\s*(\d+\.\d{3})\d*.*fig ain=(\d+) aout=(\d+) vin=(\d+) vout=(\d+) w=(\d+) h=(\d+) fps=([\d.]+) src=(\S+) path=(\S+)""")
            fun time(r: List<String>) = r[0].replace(".", "").toLong()
            val rows = shell("logcat -d -v epoch -s HearthCall:D").lines().mapNotNull { rx.find(it)?.groupValues }
                .map { it.drop(1) }.filter { time(it) in start until end }
            val out = JSONObject().put("samples", rows.size)
            // Samples are normally two seconds apart. A new transport
            // starts at zero and the outage can leave a long gap.
            fun continuous(a: List<String>, b: List<String>, i: Int) =
                time(b) - time(a) in 1L..4_000L && b[i].toLong() >= a[i].toLong()
            fun audio(after: Long, before: Long): Long {
                if (after <= 0L) return 0L
                val samples = rows.filter { time(it) in after until before }
                return samples.windowed(3).firstOrNull { window ->
                    window.zipWithNext().all { (a, b) -> continuous(a, b, 1) && b[1].toLong() > a[1].toLong() }
                }?.let { time(it.last()) } ?: 0L
            }
            if (actions.any { it.getString("who") == me && it.getString("do") == "netOn" }) {
                if (kotlin.math.abs((netOnAt - netOffAt) - (at("netOn") - at("netOff"))) > 1_000) {
                    fail("netOff", "the interruption differed from the plan by more than a second")
                }
                val before = audio(start, netOffAt)
                val after = audio(maxOf(netOnAt, validatedAt, resumedAt), at("background"))
                val foreground = audio(foregroundLiveAt, at("hangup"))
                recovery.put("beforeAudioAt", before).put("offAt", netOffAt).put("lostAt", lostAt)
                    .put("reconnectingAt", reconnectingAt).put("onAt", netOnAt)
                    .put("validatedAt", validatedAt).put("resumedAt", resumedAt).put("audioAt", after)
                    .put("foregroundAt", foregroundAt).put("foregroundLiveAt", foregroundLiveAt)
                    .put("foregroundAudioAt", foreground)
                if (lostAt == 0L || reconnectingAt == 0L) fail("netOff", "no verified outage and reconnecting screen")
                if (validatedAt == 0L || resumedAt == 0L || before == 0L || after == 0L) {
                    fail("recovery", "no validated network, live clock and advancing incoming audio before background")
                }
                if (foregroundAt == 0L || foreground == 0L) fail("foreground", "no live clock and advancing audio on return")
            }
            if (rows.size < 2) return out
            // Compute rates only within continuous sets of samples.
            fun kbps(i: Int): Long {
                val pairs = rows.zipWithNext().filter { (a, b) -> continuous(a, b, i) }
                val bytes = pairs.sumOf { (a, b) -> b[i].toLong() - a[i].toLong() }
                val ms = pairs.sumOf { (a, b) -> time(b) - time(a) }
                return bytes * 8 / maxOf(1L, ms)
            }
            fun minStretch(i: Int) = rows.windowed(6)
                .filter { window -> window.zipWithNext().all { (a, b) -> continuous(a, b, i) } }
                .minOfOrNull { w -> (w.last()[i].toLong() - w.first()[i].toLong()) * 8 / (time(w.last()) - time(w.first())) }
            out.put("audioInKbps", kbps(1)).put("audioOutKbps", kbps(2)).put("videoInKbps", kbps(3)).put("videoOutKbps", kbps(4))
                .put("audioInMinKbps10s", minStretch(1)).put("audioOutMinKbps10s", minStretch(2))
                .put("videoSizes", JSONArray(rows.map { "${it[5]}x${it[6]}" }.distinct().take(8)))
                .put("fps", JSONArray(rows.map { it[7] }.distinct().take(8)))
                .put("sources", JSONArray(rows.map { it[8] }.distinct()))
                .put("paths", JSONArray(rows.map { it[9] }.distinct()))
            return out
        }
    }

    private fun runScenario(s: JSONObject, mine: List<JSONObject>, start: Long) {
        val id = s.getString("id")
        val end = start + s.getLong("len") * 1000
        if (now() > end) {
            failures += "$id: started after its end"
            return
        }
        while (now() < start - 200) pause(minOf(1000L, start - now()))
        val run = Run(id, start, end, s)
        run.event("start")
        for (step in mine) {
            val at = start + step.getLong("at") * 1000
            while (now() < at) run.waitTick(minOf(500L, at - now()))
            val name = step.getString("do")
            // A step whose time is long gone (an earlier one held up) is
            // not done: the plan's clock is what the other clients follow.
            val due = run.due(name, at)
            if (due <= 0L || now() > due + 30_000 || now() >= end) {
                run.fail(name, "late")
                continue
            }
            run.event(name)
            try {
                run.step(step)
            } catch (e: Throwable) {
                runCatching { Shots.shot("fail-$id-$name") }
                run.fail(name, e.message ?: e.toString())
                // The shade or Recents left open by the step closed, so the
                // next steps find the app.
                if (device.currentPackageName != ctx.packageName && !run.away) {
                    device.pressBack()
                    pause(500)
                }
            }
        }
        // The scenario's time out, still reading the call.
        while (now() < end && exists("call")) run.waitTick(500)
        if (run.joinMs < 0 && mine.any { it.getString("do") in setOf("call", "answer") }) {
            run.fail("join", "call never became live")
        }
        if (exists("call")) {
            run.fail("end", "still in the call at the scenario's end")
            runCatching { compose.onNodeWithTag("call-end").performClick() }
            pause(3000)
        }
        if (run.away) back()
        shell("cmd connectivity airplane-mode disable")
        // What the system still holds once the scenario is over: the
        // call's Connection, and the app's notifications (an ongoing call's
        // left behind shows in the status bar).
        pause(2000)
        val ongoing = notifications()
        if (mine.any { it.getString("do") in setOf("call", "answer") } &&
            (Calls.connection.value != null || ongoing.any { it.id == Calls.ONGOING_ID || it.notification.channelId == Calls.CHANNEL_RING })
        ) run.fail("end", "the call still holds a connection or notification")
        val held = JSONObject()
            .put("connection", Calls.connection.value?.state ?: JSONObject.NULL)
            .put("notifications", JSONArray(ongoing.map { "${it.id}:${it.notification.channelId}" }))
        emit(run.summary().put("after", held))
        runCatching { toList() }
    }

    /** The app back in front as a person brings it: Recents, its card
     *  (the newest, in the middle). The launcher's icon would start a new
     *  task beside the test's, which the test cannot reach (run of
     *  2026-12-16: "No compose hierarchies" after it). */
    private fun back() {
        device.pressRecentApps()
        pause(1500)
        device.click(device.displayWidth / 2, device.displayHeight / 2)
        pause(1500)
    }

    private fun emit(o: JSONObject) {
        val line = "callq " + o.toString()
        Log.i("Callq", line)
        Shots.note("callq", line)
    }
}
