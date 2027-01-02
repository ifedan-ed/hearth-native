package com.danvics.hearth.talk.app

import android.app.Application
import android.app.NotificationManager
import android.content.Context
import com.danvics.hearth.app.Cores
import com.danvics.hearth.platform.AppData
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.platform.KeystoreSealer
import com.danvics.hearth.platform.SealedSecretStore
import com.danvics.hearth.platform.pushIsForHere
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.BuildConfig
import com.danvics.hearth.talk.model.CoreTalk
import com.danvics.hearth.talk.platform.ChatShortcuts
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The process: holds the one core (one per process, as Hearth's), made by
 * the first activity for the server it names, again for another server.
 */
class TalkApplication : Application() {
    private var services: TalkCore? = null

    /** Push, before anything else of Firebase runs: a call's push starts
     *  the process at TalkPushService with no screen. Set up from the
     *  build's values (hearth.push); a build without them has none. */
    override fun onCreate() {
        super.onCreate()
        com.danvics.hearth.platform.Push.start(
            this,
            com.danvics.hearth.platform.Push.Settings(BuildConfig.PUSH_APP_ID, BuildConfig.PUSH_API_KEY, BuildConfig.PUSH_PROJECT_ID, BuildConfig.PUSH_SENDER_ID),
        )
    }

    /** The secret store: the session's token and the kept account. */
    private val secrets by lazy { SealedSecretStore(File(noBackupFilesDir, "secrets.bin"), KeystoreSealer()) }

    /** A push's [data] is for whoever is signed in ([pushIsForHere]). */
    fun takesPush(data: Map<String, String>): Boolean = pushIsForHere(secrets, data)

    /** The core for [origin], made on first use; made again for another server. */
    @Synchronized
    fun services(origin: String): TalkCore {
        services?.let { if (it.origin == origin) return it }
        val events = CoreEvents()
        val hearth = Cores.make(this, origin, BuildConfig.HEARTH_ORIGIN, BuildConfig.VERSION_CODE, BuildConfig.VERSION_NAME, secrets, events)
        // A wiped device (Hearth's remote wipe): Talk deletes what it holds
        // itself, on the core's thread, before sign-in shows (TalkWipe).
        events.onWiped = { TalkWipe.wiped(this, secrets) }
        // Hearth ended the session, whatever the screens do: out of the call
        // and its LiveKit room, also behind other apps.
        scope.launch { events.signedOut.collect { OnCall.signedOut(this@TalkApplication) } }
        return TalkCore(hearth, events, origin).also { services = it }
    }

    private val scope = MainScope()

    /** What a call needs with Talk not open (answered or declined from its
     *  notification or a headset): the kept session's Talk; null when
     *  nobody is signed in. */
    internal suspend fun signedInParts(): TalkParts? {
        val origin = ServerChoice.chosen(this) ?: return null
        return withContext(Dispatchers.IO) {
            val core = services(origin)
            val account = runCatching { core.hearth.account() ?: core.hearth.restoreKept() }.getOrNull() ?: return@withContext null
            core.talk()?.let { TalkParts.live(this@TalkApplication, it, account.displayName) }
        }
    }
}

/**
 * What Hearth Talk holds for the account outside the core's folder, and
 * its removal when the session ends (the core has already deleted the
 * session, the store with the chats, Talk's keys and its opened media):
 *
 * - every sign-out, by the person or by Hearth ([signedOut]): the calls'
 *   and messages' notifications, the launcher's shortcuts to chats, the
 *   call on the screen, and the caches
 *   (photos taken, voice notes and files staged for sending);
 * - a remote wipe ([wiped]): those, then the settings (the server, the
 *   push token) and the sealed secrets with their Keystore key.
 */
internal object TalkWipe {
    fun signedOut(context: Context) {
        context.getSystemService(NotificationManager::class.java)?.cancelAll()
        ChatShortcuts.clear(context)
        OnCall.signedOut(context)
        AppData.sessionEnded(context)
    }

    fun wiped(context: Context, secrets: SealedSecretStore) {
        signedOut(context)
        AppData.wiped(context, secrets)
    }
}

/** The process's core, what it reports, and the Hearth it talks to. */
class TalkCore(val hearth: HearthInterface, val events: CoreEvents, val origin: String) {
    private var held: Pair<Long, CoreTalk>? = null

    /** The signed-in account's Talk: one for the screens and the calls (a
     *  second would not hear of the first's calls). Null when it cannot run. */
    @Synchronized
    fun talk(): CoreTalk? {
        val user = hearth.account()?.userId ?: return null
        held?.let { (of, talk) -> if (of == user) return talk }
        return try {
            CoreTalk.of(hearth).also { held = user to it }
        } catch (e: CoreException) {
            null
        }
    }

    /** The session ended: the next one gets a Talk of its own. */
    @Synchronized
    fun forgetTalk() {
        held = null
    }
}
