package com.danvics.hearth.talk

import android.content.Intent
import android.os.ParcelFileDescriptor
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not part of the suite: the lane's `live` step with HN_ONLY=talk-call,
 * against a real Hearth (runner argument hearthOrigin) with two temporary
 * accounts read from /data/local/tmp/hearth-live (A's user and password:
 * the app; the lane removes the file after). The other side is a browser:
 * Hearth's web/golive/app-call.spec.ts, signed in as B ("Callq Ben") and
 * run beside this test, opens Talk (so B's Talk is set up) and answers;
 * the app makes the Encrypted direct chat with B.
 *
 * Twice the app calls B:
 *  1. B answers; the call goes on for `callSeconds` (runner argument,
 *     default 300) while the call's line is read every second: it must
 *     never say Reconnecting, and B's sound must keep arriving and this
 *     phone's keep going out (the debug build's "HearthCall" log line,
 *     every ten seconds); then the app hangs up (the browser checks that
 *     it says Call ended).
 *  2. B answers and hangs up after a while: the app must say Call ended
 *     before its call screen closes.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveTalkCall {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val seconds = InstrumentationRegistry.getArguments().getString("callSeconds")?.toInt() ?: 300

    private fun shell(cmd: String): String {
        val fd = instrumentation.uiAutomation.executeShellCommand(cmd)
        return ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes() }.toString(Charsets.UTF_8)
    }

    /** The call's line as drawn (the time, Calling, Reconnecting, Call ended), or null with no call screen. */
    private fun line(): String? = runCatching {
        compose.onNodeWithTag("call-time").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text)?.joinToString("") { it.text }
    }.getOrNull()

    /** The debug build's audio figures so far: (received, sent) bytes, one pair every ten seconds. */
    private fun audio(): List<Pair<Long, Long>> =
        Regex("""audio in=(\d+) out=(\d+)""").findAll(shell("logcat -d -s HearthCall:D")).map { it.groupValues[1].toLong() to it.groupValues[2].toLong() }.toList()

    /** Calls B from the open chat and waits until B answered (the line counts). */
    private fun callAndWaitForAnswer() {
        compose.onNodeWithTag("voice-call").performClick()
        compose.waitUntilAtLeastOneExists(hasTestTag("call"), 30_000)
        compose.waitUntil(120_000) { line()?.matches(Regex("""\d+:\d\d(:\d\d)?""")) == true }
    }

    @Test
    fun callsWithTheWeb() {
        val (userA, passA) = shell("cat /data/local/tmp/hearth-live").lines()
        val pkg = instrumentation.targetContext.packageName
        for (p in listOf("RECORD_AUDIO", "CAMERA", "POST_NOTIFICATIONS")) shell("pm grant $pkg android.permission.$p")
        val ctx = instrumentation.targetContext
        ctx.getSharedPreferences("server", android.content.Context.MODE_PRIVATE).edit().clear().commit()
        ServerChoice.choose(ctx, Shots.origin)
        try {
            ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { Shots.guard("live-call") {
                compose.until("login")
                compose.onNodeWithTag("login").performTextInput(userA)
                compose.onNodeWithTag("password").performTextInput(passA)
                compose.onNodeWithTag("password").performImeAction()
                // The Encrypted direct chat with B, made here once B's Talk is
                // set up (the browser opens Talk): New chat tried again until
                // the chat opens.
                compose.waitUntilAtLeastOneExists(hasTestTag("new-chat-button"), 60_000)
                compose.onNodeWithTag("new-chat-button").performClick()
                compose.until("people-search")
                val until = System.currentTimeMillis() + 900_000
                while (true) {
                    compose.onNodeWithTag("people-search").performTextClearance()
                    compose.onNodeWithTag("people-search").performTextInput("Callq Ben")
                    val found = runCatching { compose.waitUntilAtLeastOneExists(hasTestTag("person:Callq Ben"), 20_000) }.isSuccess
                    if (found) compose.onNodeWithTag("person:Callq Ben").performClick()
                    if (found && runCatching { compose.waitUntilAtLeastOneExists(hasTestTag("voice-call"), 20_000) }.isSuccess) break
                    check(System.currentTimeMillis() < until) { "no chat with Callq Ben in 15 minutes" }
                    Thread.sleep(15_000)
                }

                // 1. The long call.
                shell("logcat -c")
                callAndWaitForAnswer()
                Shots.shot("live-call-answered")
                val lines = ArrayList<String>()
                val until = System.currentTimeMillis() + seconds * 1000L
                while (System.currentTimeMillis() < until) {
                    val now = line() ?: error("the call screen closed after ${lines.size} s: ${lines.takeLast(5)}")
                    lines += now
                    if (lines.size == seconds / 2) Shots.shot("live-call-middle")
                    Thread.sleep(1000)
                }
                val heard = audio()
                Shots.note("live-call", "lines=${lines.distinct().take(20)} audio=$heard")
                compose.onNodeWithTag("call-end").performClick()
                compose.waitUntilDoesNotExist(hasTestTag("call"), 10_000)
                assertEquals("Reconnecting shown: ${lines.filter { "Reconnecting" in it }.size} s", 0, lines.count { "Reconnecting" in it })
                // Every ten-second figure above the last: sound both ways all along.
                assertTrue("too few audio figures: $heard", heard.size >= seconds / 10 - 2)
                val steady = heard.drop(1).zipWithNext().all { (a, b) -> b.first > a.first && b.second > a.second }
                assertTrue("sound not arriving or not going out all along: $heard", steady)

                // 2. B answers and hangs up: Call ended, then the screen closes.
                callAndWaitForAnswer()
                compose.waitUntil(120_000) { line() == "Call ended" || line() == null }
                val said = line()
                Shots.shot("live-call-ended")
                assertEquals("the line as B hung up", "Call ended", said)
                compose.waitUntilDoesNotExist(hasTestTag("call"), 10_000)
            } }
        } finally {
            ctx.getSharedPreferences("server", android.content.Context.MODE_PRIVATE).edit().clear().commit()
        }
    }
}
