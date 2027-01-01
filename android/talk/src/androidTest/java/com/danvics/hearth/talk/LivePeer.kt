package com.danvics.hearth.talk

import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.core.CoreConfig
import com.danvics.hearth.core.CoreObserver
import com.danvics.hearth.core.Hearth
import com.danvics.hearth.core.SecretStore
import com.danvics.hearth.talk.model.CoreTalk
import com.danvics.hearth.talk.model.TalkEvent
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.json.JSONObject

/**
 * Another phone on a real Hearth, inside a live check's process: a core of
 * its own with [user]'s session, and Talk over it, which hears what that
 * phone would. Kept on the device under [folder] between runs: one phone,
 * with its Talk's keys.
 */
class LivePeer(folder: String, user: String, pass: String) {
    /** Who that phone shows as typing, each time it changes, by its clock. */
    class Typing(val atMs: Long, val room: Long, val names: List<String>)

    private val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.noBackupFilesDir, folder).apply { mkdirs() }
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    val typing = CopyOnWriteArrayList<Typing>()
    private val hearth = Hearth(
        CoreConfig(origin = Shots.origin, dataDir = File(dir, "core").path, platform = "android", build = BuildConfig.VERSION_CODE.toUInt(),
            version = BuildConfig.VERSION_NAME, deviceName = "The other end"),
        Kept(File(dir, "secrets.json")), Quiet,
    )
    private val me = runBlocking { hearth.restoreKept() ?: run { hearth.signIn(user, pass); checkNotNull(hearth.account()) } }
    val name: String = me.displayName
    val talk = CoreTalk.of(hearth)

    init {
        scope.launch {
            talk.events.collect { e -> if (e is TalkEvent.Typing) typing += Typing(System.currentTimeMillis(), e.roomId, e.names) }
        }
        // Without its keys (a second phone never unlocked) it still hears
        // the live stream.
        runBlocking { runCatching { talk.open() } }
        talk.start()
    }

    /** [username]'s id, once their Talk is set up. */
    fun find(username: String): Long {
        val until = System.currentTimeMillis() + 120_000
        while (true) {
            val id = runBlocking { runCatching { talk.people(username).firstOrNull { it.username == username }?.userId }.getOrNull() }
            if (id != null) return id
            check(System.currentTimeMillis() < until) { "nobody found" }
            Thread.sleep(2_000)
        }
    }

    private class Kept(private val file: File) : SecretStore {
        private val held = if (file.exists()) JSONObject(file.readText()) else JSONObject()
        @Synchronized override fun get(key: String): String? = if (held.has(key)) held.getString(key) else null
        @Synchronized override fun set(key: String, value: String) { held.put(key, value); file.writeText(held.toString()) }
        @Synchronized override fun delete(key: String) { held.remove(key); file.writeText(held.toString()) }
    }

    private object Quiet : CoreObserver {
        override fun folderChanged(path: String) = Unit
        override fun signedOut() = Unit
        override fun wiped() = Unit
        override fun transfersChanged() = Unit
        override fun transferProgress(id: Long, done: Long, size: Long, perSecond: Long) = Unit
        override fun transferNotice(text: String) = Unit
    }
}
