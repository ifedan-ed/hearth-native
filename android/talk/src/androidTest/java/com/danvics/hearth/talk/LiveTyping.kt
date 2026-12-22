package com.danvics.hearth.talk

import android.content.Context
import android.content.Intent
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.app.TalkApplication
import com.danvics.hearth.talk.platform.ChatNotifications
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not part of the suite: the lane's `live` step with HN_ONLY=talk-typing.
 * "typing…" between three people on a real Hearth, each shown what a person
 * would see: the app here (its header and its list), Hearth's own web page
 * in a browser beside the emulator (ci/talk-live/typing-web.mjs, driven at
 * 127.0.0.1:18991) and a second phone's core ([LivePeer]); in a direct chat
 * and a group, Encrypted and Standard.
 *
 * What is asked of it: shown within a second of the first key, gone at once
 * when the message comes and about five seconds after the last key, again
 * for the next message however soon, never one's own on another phone, and
 * nothing from someone whose own Typing setting is off. Every check is
 * recorded with its time and the rest go on; the test fails at the end
 * naming each that failed.
 *
 * /data/local/tmp/hearth-live holds six lines: the user and password of the
 * app, of the web and of the second phone.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveTyping {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val ctx: Context get() = instrumentation.targetContext
    private val failures = ArrayList<String>()
    private lateinit var other: LivePeer
    private lateinit var mine: LivePeer

    private fun now() = System.currentTimeMillis()

    private fun shell(cmd: String): String {
        val fd = instrumentation.uiAutomation.executeShellCommand(cmd)
        return ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes() }.toString(Charsets.UTF_8)
    }

    private fun note(what: String) {
        Log.i("Typing", what)
        Shots.note("typing", what)
    }

    private fun check(what: String, ok: Boolean, seen: String) {
        note("${if (ok) "ok  " else "FAIL"} $what: $seen")
        if (!ok) failures += "$what: $seen"
    }

    // --- The web page beside the emulator ------------------------------------

    /** The browser's clock less this device's. */
    private var webAhead = 0L

    private fun raw(step: String, vararg q: Pair<String, Any>): String {
        val query = q.joinToString("&") { "${it.first}=${URLEncoder.encode("${it.second}", "UTF-8").replace("+", "%20")}" }
        val c = URL("http://127.0.0.1:18991/$step?$query").openConnection() as HttpURLConnection
        c.readTimeout = 90_000
        val text = (if (c.responseCode < 400) c.inputStream else c.errorStream).use { it.readBytes().decodeToString() }
        kotlin.check(c.responseCode < 400) { "the web page, $step: $text" }
        return text
    }

    private fun web(step: String, vararg q: Pair<String, Any>) = JSONObject(raw(step, *q))

    /** A step of the web's while the app goes on being drawn. */
    private fun webMeanwhile(step: String, vararg q: Pair<String, Any>): () -> JSONObject {
        var done: Result<JSONObject>? = null
        Thread { done = runCatching { web(step, *q) } }.start()
        return {
            until(90_000) { done != null }
            done!!.getOrThrow()
        }
    }

    /** When the web showed (or no longer showed) typing: this device's time,
     *  [shows] true for the header's or a row's line. */
    private class Shown(val atMs: Long, val header: Boolean, val row: Boolean)

    private fun webShown(): List<Shown> {
        val log = JSONArray(raw("log"))
        return (0 until log.length()).map(log::getJSONObject).map {
            Shown(it.getLong("t") - webAhead, "typing" in it.getString("header"), it.getJSONArray("rows").length() > 0)
        }
    }

    // --- The app's own screens ------------------------------------------------

    /** Draws and waits (the composition runs on the test's clock). */
    private fun until(ms: Long, ok: () -> Boolean): Boolean {
        val end = now() + ms
        while (!ok()) {
            if (now() > end) return false
            val step = now() + 40
            try {
                compose.waitUntil(5_000) { now() >= step }
            } catch (_: IllegalStateException) {
                Thread.sleep(40)
            }
        }
        return true
    }

    private fun pause(ms: Long) { until(ms) { false } }

    private fun header(): Boolean = runCatching {
        compose.onAllNodesWithTag("presence").fetchSemanticsNodes().any { n ->
            n.config.getOrNull(SemanticsProperties.Text).orEmpty().any { "typing" in it.text }
        }
    }.getOrDefault(false)

    private fun row(): Boolean = runCatching {
        compose.onAllNodes(hasText("typing…"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    }.getOrDefault(false)

    private fun openInApp(room: Long) {
        instrumentation.runOnMainSync { ChatNotifications.opened.value = room }
        kotlin.check(until(20_000) { ChatNotifications.onScreen == room }) { "the app did not open the chat" }
        compose.until("field")
        pause(1_500)
    }

    /** Real key presses, as a keyboard's; the time of the first and the last. */
    private fun typeInApp(text: String): Pair<Long, Long> {
        compose.onNodeWithTag("field").performClick()
        pause(300)
        val first = now()
        for (c in text) {
            instrumentation.sendStringSync("$c")
            pause(120)
        }
        return first to now()
    }

    private fun sendFromApp() {
        compose.onNodeWithTag("send").performClick()
        until(3_000) { compose.onAllNodesWithTag("send").fetchSemanticsNodes().isEmpty() }
    }

    // --- The checks -------------------------------------------------------------

    private fun shownWithin(what: String, first: Long, at: Long?) =
        check(what, at != null && at - first <= SOON_MS, if (at == null) "never shown" else "after ${at - first} ms")

    private fun ended(what: String, last: Long, at: Long?, least: Long, most: Long) =
        check(what, at != null && at - last in least..most, if (at == null) "still shown" else "after ${at - last} ms")

    /** One chat, each of the three writing in turn. */
    private fun chat(name: String, room: Long, withWeb: Boolean, withOther: Boolean) {
        note("== $name")
        openInApp(room)
        if (withWeb) web("open", "room" to room)
        pause(1_500)

        if (withWeb) {
            // The web writes: the app's header, the second phone.
            webShown(); other.typing.clear()
            val typing = webMeanwhile("type", "text" to "on my way")
            until(6_000) { header() }.let { seen ->
                val at = now()
                val t = typing()
                shownWithin("$name: web writes, the app's header", t.getLong("first") - webAhead, at.takeIf { seen })
                if (withOther) shownWithin("$name: web writes, the second phone", t.getLong("first") - webAhead, other.typing.firstOrNull { it.room == room && it.names.isNotEmpty() }?.atMs)
                if (seen) Shots.shot("typing-${name.replace(' ', '-')}")
                val gone = until(9_000) { !header() }
                ended("$name: web stops, the app's header", t.getLong("last") - webAhead, now().takeIf { gone }, 1_000, GONE_MS)
            }
            // Again, and the message comes.
            web("clear"); pause(500)
            web("type", "text" to "here now")
            val seen = until(3_000) { header() }
            val sent = web("send").getLong("t") - webAhead
            val gone = until(6_000) { !header() }
            check("$name: web sends, the app's header had it", seen, "$seen")
            ended("$name: web sends, the app's header", sent, now().takeIf { gone }, -500, AT_ONCE_MS)
            // The next message, begun at once.
            val next = webMeanwhile("type", "text" to "ok", "every" to 200)
            val again = until(2_500) { header() }
            val at = now()
            shownWithin("$name: web writes the next message at once, the app's header", next().getLong("first") - webAhead, at.takeIf { again })
            web("send"); pause(1_500)
        }

        // The app writes: the web's header, the second phone; not this
        // person's own second phone.
        if (withWeb) webShown()
        other.typing.clear(); mine.typing.clear()
        val (first, last) = typeInApp("see you soon")
        pause(GONE_MS + 500)
        if (withWeb) {
            val log = webShown()
            shownWithin("$name: the app writes, the web's header", first, log.firstOrNull { it.header }?.atMs)
            shownWithin("$name: the app writes, the web's list", first, log.firstOrNull { it.row }?.atMs)
            ended("$name: the app stops, the web's header", last, log.takeIf { l -> l.any { it.header } }?.last()?.takeIf { !it.header }?.atMs, 1_000, GONE_MS)
        }
        if (withOther) {
            val heard = other.typing.filter { it.room == room }
            shownWithin("$name: the app writes, the second phone", first, heard.firstOrNull { it.names.isNotEmpty() }?.atMs)
            ended("$name: the app stops, the second phone", last, heard.takeIf { h -> h.any { it.names.isNotEmpty() } }?.last()?.takeIf { it.names.isEmpty() }?.atMs, 1_000, GONE_MS)
        }
        check("$name: never one's own on one's other phone", mine.typing.none { it.room == room && it.names.isNotEmpty() }, "${mine.typing.count { it.room == room }} heard")
        // It is sent, and the next message begun at once.
        if (withWeb) webShown()
        other.typing.clear()
        sendFromApp()
        val (again, _) = typeInApp("ok")
        pause(1_500)
        if (withWeb) shownWithin("$name: the app writes the next message at once, the web's header", again, webShown().firstOrNull { it.header && it.atMs >= again - 200 }?.atMs)
        if (withOther) shownWithin("$name: the app writes the next message at once, the second phone", again, other.typing.firstOrNull { it.room == room && it.names.isNotEmpty() && it.atMs >= again - 200 }?.atMs)
        // And a short one straight after that, as people write.
        if (withWeb) webShown()
        other.typing.clear()
        sendFromApp()
        val (third, _) = typeInApp("no")
        pause(800)
        if (withWeb) shownWithin("$name: the app writes a third short message, the web's header", third, webShown().firstOrNull { it.header && it.atMs >= third - 200 }?.atMs)
        if (withOther) shownWithin("$name: the app writes a third short message, the second phone", third, other.typing.firstOrNull { it.room == room && it.names.isNotEmpty() && it.atMs >= third - 200 }?.atMs)
        sendFromApp()
        pause(1_000)

        if (withOther) {
            // The second phone writes: the app, the web, and this person's
            // own second phone (which so proves it was listening above).
            if (withWeb) webShown()
            mine.typing.clear()
            val t = now()
            other.talk.typing(room)
            val seen = until(4_000) { header() }
            shownWithin("$name: the second phone writes, the app's header", t, now().takeIf { seen })
            pause(500)
            if (withWeb) shownWithin("$name: the second phone writes, the web's header", t, webShown().firstOrNull { it.header }?.atMs)
            shownWithin("$name: the second phone writes, one's own other phone", t, mine.typing.firstOrNull { it.room == room && it.names.isNotEmpty() }?.atMs)
            until(9_000) { !header() }
        }
    }

    private fun toList() {
        val device = UiDevice.getInstance(instrumentation)
        repeat(3) {
            if (until(1_500) { runCatching { compose.onAllNodesWithTag("new-chat-button").fetchSemanticsNodes().isNotEmpty() }.getOrDefault(false) }) return
            device.pressBack()
        }
        compose.until("new-chat-button")
    }

    /** The second phone writes while the app shows its list. */
    private fun list(name: String, room: Long) {
        pause(3_200)
        val t = now()
        other.talk.typing(room)
        val seen = until(4_000) { row() }
        shownWithin("$name: the second phone writes, the app's list", t, now().takeIf { seen })
        if (seen) Shots.shot("typing-list-${name.replace(' ', '-')}")
        val gone = until(9_000) { !row() }
        ended("$name: the second phone stops, the app's list", t, now().takeIf { gone }, 1_000, GONE_MS)
    }

    @Test
    fun typing() {
        val accounts = shell("cat /data/local/tmp/hearth-live").lines()
        val (userA, passA, userB) = accounts
        val (userC, passC) = accounts.drop(4)
        shell("pm grant ${ctx.packageName} android.permission.POST_NOTIFICATIONS")
        ctx.getSharedPreferences("server", Context.MODE_PRIVATE).edit().clear().commit()
        ServerChoice.choose(ctx, Shots.origin)
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java))
        Shots.guard("typing") {
            compose.until("login")
            compose.onNodeWithTag("login").performTextInput(userA)
            compose.onNodeWithTag("password").performTextInput(passA)
            compose.onNodeWithTag("password").performImeAction()
            compose.waitUntilAtLeastOneExists(hasTestTag("new-chat-button"), 90_000)
            pause(3_000)
            val asked = now()
            webAhead = web("time").getLong("t") - (asked + now()) / 2
            note("the browser's clock is $webAhead ms ahead")

            other = LivePeer("typing-other", userC, passC)
            mine = LivePeer("typing-mine", userA, passA)
            val app = checkNotNull((ctx.applicationContext as TalkApplication).services(Shots.origin).talk())
            val a = other.find(userA)
            val b = other.find(userB)
            val c = other.talk.me()

            // Groups first, made by the second phone: the app has met
            // neither of the others when they write there.
            val groups = listOf(false, true).associateWith { standard ->
                runBlocking { other.talk.createGroup(if (standard) "Trio plain" else "Trio sealed", listOf(a, b), standard) }.also { other.talk.sendText(it, "Hello", null) }
            }
            for ((standard, room) in groups) {
                val name = "group ${if (standard) "Standard" else "Encrypted"}"
                check("$name: in the app's list", until(30_000) { app.room(room) != null }, "waited")
                toList()
                list("$name, never opened", room)
            }
            val direct = listOf(false, true).associateWith { standard ->
                runBlocking { app.openDirect(c, standard) to app.openDirect(b, standard) }
            }
            for (standard in listOf(false, true)) {
                val kind = if (standard) "Standard" else "Encrypted"
                chat("direct $kind with the second phone", direct.getValue(standard).first, withWeb = false, withOther = true)
                chat("direct $kind with the web", direct.getValue(standard).second, withWeb = true, withOther = false)
                chat("group $kind", groups.getValue(standard), withWeb = true, withOther = true)
                toList()
                list("direct $kind", direct.getValue(standard).first)
                list("group $kind", groups.getValue(standard))
            }

            note("== two chats, one straight after the other")
            other.typing.clear()
            openInApp(direct.getValue(false).first)
            typeInApp("one")
            compose.onNodeWithTag("field").performTextClearance()
            openInApp(groups.getValue(false))
            pause(3_500)
            typeInApp("a")
            other.typing.clear()
            instrumentation.runOnMainSync { ChatNotifications.opened.value = direct.getValue(false).first }
            until(5_000) { ChatNotifications.onScreen == direct.getValue(false).first }
            val (first, _) = typeInApp("b")
            pause(1_500)
            shownWithin("a second chat within three seconds", first, other.typing.firstOrNull { it.room == direct.getValue(false).first && it.names.isNotEmpty() }?.atMs)

            note("== the web's Typing setting off")
            val room = groups.getValue(true)
            openInApp(room)
            web("open", "room" to room)
            web("switch", "typing" to false)
            other.typing.clear()
            web("type", "text" to "quietly")
            pause(1_500)
            check("setting off: nobody is told", !header() && other.typing.none { it.names.isNotEmpty() }, "header ${header()}")
            webShown()
            val t = now()
            other.talk.typing(room)
            pause(2_000)
            shownWithin("setting off: they still see the others", t, webShown().firstOrNull { it.header }?.atMs)
            web("switch", "typing" to true)
            web("shot", "name" to "end")
        }
        assertTrue("${failures.size} failed:\n" + failures.joinToString("\n"), failures.isEmpty())
    }

    private companion object {
        /** Shown this soon after the first key. */
        const val SOON_MS = 1_000L
        /** Gone this soon after the message came. */
        const val AT_ONCE_MS = 1_200L
        /** Gone by this long after the last key (about five seconds after
         *  the last signal, which goes out at most every three). */
        const val GONE_MS = 6_000L
    }
}
