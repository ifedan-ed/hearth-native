package com.danvics.hearth.core

import com.danvics.hearth.testCore
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

/**
 * Standard rooms against a real Hearth, through the core's bindings as
 * Hearth Talk calls them: skipped unless HN_LIVE_ORIGIN names one and
 * HN_LIVE_USER / HN_LIVE_PASSWORD and HN_LIVE_USER2 / HN_LIVE_PASSWORD2
 * two temporary accounts (made for the run, deleted after; never a real
 * person's).
 *
 * Before the run, the first account's "Imported alone" (a room of one)
 * and "Imported pair" (with the second) are made on Hearth as Standard
 * rooms, each with a line written by the server through a webhook, as an
 * import writes them. The test reads those lines, sends text and a file
 * in both, starts a call in both, and the second account reads what the
 * first sent and answers. Builds before Standard rooms showed such rooms
 * as "Cannot be read on this device" and their calls failed with 422.
 *
 *   HN_UNIT_TESTS=com.danvics.hearth.core.LiveStandardRoomTest x86run native <checkout> android test
 */
class LiveStandardRoomTest {
    @get:Rule val tmp = TemporaryFolder()

    private val env = System.getenv()

    @Test
    fun importedStandardRoomsReadSendAndCall() = runBlocking {
        val origin = env["HN_LIVE_ORIGIN"]
        assumeTrue("no live Hearth named", !origin.isNullOrEmpty())
        val a = signedIn(origin!!, "a", env.getValue("HN_LIVE_USER"), env.getValue("HN_LIVE_PASSWORD"))
        val b = signedIn(origin, "b", env.getValue("HN_LIVE_USER2"), env.getValue("HN_LIVE_PASSWORD2"))

        a.syncRooms()
        val alone = roomNamed(a, "Imported alone")
        val pair = roomNamed(a, "Imported pair")
        val file = File(tmp.root, "notes.txt").apply { writeText("A file sent to a Standard room\n") }
        for (room in listOf(alone, pair)) {
            assertTrue("${room.name} is Standard", room.standard)
            a.syncRoom(room.id)
            val page = a.messages(room.id, null, 50u)
            assertTrue("${room.name}: nothing unreadable", page.none { it.body is TalkBody.Unreadable })
            val line = page.single { (it.body as? TalkBody.Text)?.text == "Line from the import" }
            assertTrue("${room.name}: the import's line is the server's", line.bot)

            // Text and a file go, unsealed, and are numbered by Hearth.
            val text = a.sendText(room.id, "Text in ${room.name}", null)
            val sent = a.sendFile(room.id, file.path, "text/plain", file.name, 0u, 0u, "", null)
            until("${room.name}: both sends numbered") {
                a.syncRoom(room.id)
                a.messages(room.id, null, 50u).count { (it.key == text.key || it.key == sent.key) && it.seq > 0 } == 2
            }

            // A call starts (its notice unsealed, as the room is): LiveKit's
            // address and token, and a 32-byte key.
            val call = a.startCall(room.id, false)
            assertEquals(32, call.key.size)
            assertTrue(call.url.startsWith("wss://") && call.token.isNotEmpty())
            a.leftCall(call.callId)
        }

        // The other member reads the pair's lines (the file's bytes too)
        // and answers; the first reads the answer.
        b.syncRooms()
        val theirs = roomNamed(b, "Imported pair")
        b.syncRoom(theirs.id)
        val seen = b.messages(theirs.id, null, 50u)
        assertTrue("nothing unreadable for the other member", seen.none { it.body is TalkBody.Unreadable })
        assertTrue(seen.any { (it.body as? TalkBody.Text)?.text == "Text in Imported pair" && !it.own })
        val got = seen.single { it.body is TalkBody.File }
        assertEquals(file.readText(), File(b.attachment(theirs.id, got.key)).readText())
        val answer = b.sendText(theirs.id, "Answer from the other member", null)
        until("the answer numbered") {
            b.syncRoom(theirs.id)
            b.messages(theirs.id, null, 50u).any { it.key == answer.key && it.seq > 0 }
        }
        until("the answer read by the first") {
            a.syncRoom(pair.id)
            a.messages(pair.id, null, 50u).any { (it.body as? TalkBody.Text)?.text == "Answer from the other member" && !it.own }
        }

        // A Standard group made here with the other member: marked, and
        // its first line reaches them.
        val them = a.people(env.getValue("HN_LIVE_USER2")).first { it.username == env.getValue("HN_LIVE_USER2") }
        val made = a.createGroup("Made in the app", listOf(them.userId), true)
        assertTrue(a.room(made)!!.standard)
        a.sendText(made, "First line here", null)
        until("the new group's line read by the other member") {
            b.syncRooms()
            val r = b.rooms().firstOrNull { it.name == "Made in the app" } ?: return@until false
            b.syncRoom(r.id)
            r.standard && b.messages(r.id, null, 50u).any { (it.body as? TalkBody.Text)?.text == "First line here" }
        }
    }

    /** A core signed in as [user], with Talk opened over it. */
    private suspend fun signedIn(origin: String, dir: String, user: String, password: String): Talk {
        val h = testCore(origin, File(tmp.root, dir))
        assertTrue(h.signIn(user, password) is SignInStep.SignedIn)
        val talk = h.talk(Quiet)
        // A new account has no Talk keys yet; Standard rooms need none.
        runCatching { talk.open() }
        return talk
    }

    private fun roomNamed(talk: Talk, name: String) = talk.rooms().single { it.name == name }

    /** Polls [ok] once a second for up to 60 s. */
    private suspend fun until(what: String, ok: suspend () -> Boolean) {
        repeat(60) {
            if (ok()) return
            delay(1_000)
        }
        throw AssertionError("$what: not within 60 s")
    }

    /** Talk's observer, unused: the test reads the store after each sync. */
    private object Quiet : TalkObserver {
        override fun streamResumed() {}
        override fun roomsChanged() {}
        override fun roomChanged(roomId: Long) {}
        override fun typing(roomId: Long, names: List<String>) {}
        override fun callIncoming(invite: CallInvite) {}
        override fun callChanged(roomId: Long, callId: Long, active: Boolean) {}
        override fun ringStopped(roomId: Long, callId: Long) {}
        override fun callKey(callId: Long, key: ByteArray, keyIndex: UInt) {}
        override fun keyState(state: TalkKeyState) {}
    }
}
