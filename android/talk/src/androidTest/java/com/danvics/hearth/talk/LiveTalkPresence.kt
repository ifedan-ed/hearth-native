package com.danvics.hearth.talk

import android.content.Intent
import android.os.ParcelFileDescriptor
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.talk.app.TalkActivity
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicBoolean
import com.danvics.hearth.signin.ServerChoice
import org.json.JSONObject
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not part of the suite: the lane's `live` step with HN_ONLY=talk-presence,
 * against a real Hearth (runner argument hearthOrigin) with two temporary
 * accounts read from /data/local/tmp/hearth-live (four lines: A's user and
 * password, B's; put there by the lane, removed after; never in arguments
 * or the log). Hearth shows the presence only of people who have set
 * Talk up, so the app first signs in as B (which makes B's Talk keys) and
 * out again. Then the app signs in as A; B is this test, talking to Hearth
 * itself: it makes a Standard direct chat with A, holds Hearth's event
 * stream open (so B is online), and says it is typing. The app must show
 * B online and typing in the chat's header; and A typing in the app must
 * reach B's stream as a typing event for that chat.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveTalkPresence {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    private fun shell(cmd: String): String {
        val fd = instrumentation.uiAutomation.executeShellCommand(cmd)
        return ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes() }.toString(Charsets.UTF_8)
    }

    /** A call of Hearth's API as an app (B's side). */
    private fun call(method: String, path: String, token: String?, body: String?): JSONObject {
        val c = URL("${Shots.origin}/api/v1$path").openConnection() as HttpURLConnection
        c.requestMethod = method
        c.setRequestProperty("X-Hearth-Client", "app")
        c.setRequestProperty("X-Hearth-App", "live/1")
        token?.let { c.setRequestProperty("Authorization", "Bearer $it") }
        if (body != null) {
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use { it.write(body.toByteArray()) }
        }
        val code = c.responseCode
        val text = (if (code < 400) c.inputStream else c.errorStream)?.use { it.readBytes().toString(Charsets.UTF_8) }.orEmpty()
        c.disconnect()
        check(code < 300) { "$method $path: $code $text" }
        return if (text.isBlank()) JSONObject() else JSONObject(text)
    }

    @Test
    fun typingAndOnlineBothWays() {
        val lines = shell("cat /data/local/tmp/hearth-live").lines()
        val (userA, passA, userB, passB) = lines
        val a = call("POST", "/auth/signin", null, JSONObject().put("login", userA).put("password", passA).toString())
        val aId = a.getJSONObject("user").getLong("id")
        call("POST", "/auth/signout", a.getString("token"), null)
        val b = call("POST", "/auth/signin", null, JSONObject().put("login", userB).put("password", passB).toString())
        val token = b.getString("token")
        val bName = b.getJSONObject("user").getString("displayName")
        val room = call("POST", "/talk/rooms", token,
            """{"kind":"direct","members":[$aId],"standard":true}""").getLong("id")

        // B's live stream: open (B online) for the whole test; A's typing
        // in this room is noted as it arrives.
        val heardTyping = AtomicBoolean(false)
        val going = AtomicBoolean(true)
        val stream = Thread {
            val c = URL("${Shots.origin}/api/v1/events").openConnection() as HttpURLConnection
            c.setRequestProperty("Authorization", "Bearer $token")
            c.setRequestProperty("X-Hearth-Client", "app")
            c.setRequestProperty("Accept", "text/event-stream")
            c.readTimeout = 0
            runCatching {
                c.inputStream.bufferedReader().useLines { seq ->
                    for (line in seq) {
                        if (!going.get()) break
                        if (!line.startsWith("data:")) continue
                        val ev = runCatching { JSONObject(line.removePrefix("data:").trim()) }.getOrNull() ?: continue
                        if (ev.optString("t") == "typing" && ev.optLong("room") == room && ev.optLong("user") == aId) heardTyping.set(true)
                    }
                }
            }
            c.disconnect()
        }.apply { isDaemon = true; start() }

        val ctx = instrumentation.targetContext
        ctx.getSharedPreferences("server", android.content.Context.MODE_PRIVATE).edit().clear().commit()
        ServerChoice.choose(ctx, Shots.origin)
        try {
            ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { Shots.guard("live-presence") {
                // B's Talk set up by the app, then signed out.
                compose.until("login")
                compose.onNodeWithTag("login").performTextInput(userB)
                compose.onNodeWithTag("password").performTextInput(passB)
                compose.onNodeWithTag("password").performImeAction()
                compose.waitUntilAtLeastOneExists(hasTestTag("nav:Settings"), 60_000)
                compose.waitUntilAtLeastOneExists(hasTestTag("row:${a.getJSONObject("user").getString("displayName")}"), 60_000)
                compose.onNodeWithTag("nav:Settings").performClick()
                compose.until("settings-sign-out")
                compose.onNodeWithTag("settings-sign-out").performScrollTo().performClick()
                compose.until("sign-out-confirm")
                compose.onNodeWithTag("sign-out-confirm").performClick()
                compose.until("login")
                compose.onNodeWithTag("login").performTextInput(userA)
                compose.onNodeWithTag("password").performTextInput(passA)
                compose.onNodeWithTag("password").performImeAction()
                compose.waitUntilAtLeastOneExists(hasTestTag("row:$bName"), 60_000)
                compose.onNodeWithTag("row:$bName").performClick()
                compose.until("field")
                // B is online: their stream is open.
                compose.waitUntilAtLeastOneExists(hasTestTag("presence") and hasText("online", ignoreCase = true), 30_000)
                Shots.shot("live-online")
                // B types: the header says so.
                call("POST", "/talk/rooms/$room/typing", token, null)
                compose.waitUntilAtLeastOneExists(hasTestTag("presence") and hasText("typing", substring = true, ignoreCase = true), 15_000)
                Shots.shot("live-typing")
                // A types: B's stream hears it.
                compose.onNodeWithTag("field").performTextInput("Hello from the app")
                compose.waitUntil(15_000) { heardTyping.get() }
            } }
        } finally {
            going.set(false)
            stream.interrupt()
            runCatching { call("POST", "/auth/signout", token, null) }
            ctx.getSharedPreferences("server", android.content.Context.MODE_PRIVATE).edit().clear().commit()
        }
    }
}
