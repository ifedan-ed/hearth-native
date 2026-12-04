package com.danvics.hearth.talk.app

import android.app.Application
import com.danvics.hearth.app.Cores
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.platform.KeystoreSealer
import com.danvics.hearth.platform.SealedSecretStore
import com.danvics.hearth.talk.BuildConfig
import java.io.File

/**
 * The process: holds the one core (one per process, as Hearth's), made by
 * the first activity for the server it names, again for another server.
 */
class TalkApplication : Application() {
    private var services: TalkCore? = null

    /** The secret store: the session's token and the kept account. */
    private val secrets by lazy { SealedSecretStore(File(noBackupFilesDir, "secrets.bin"), KeystoreSealer()) }

    /** The core for [origin], made on first use; made again for another server. */
    @Synchronized
    fun services(origin: String): TalkCore {
        services?.let { if (it.origin == origin) return it }
        val events = CoreEvents()
        val hearth = Cores.make(this, origin, BuildConfig.HEARTH_ORIGIN, BuildConfig.VERSION_CODE, BuildConfig.VERSION_NAME, secrets, events)
        return TalkCore(hearth, events, origin).also { services = it }
    }
}

/** The process's core, what it reports, and the Hearth it talks to. */
class TalkCore(val hearth: HearthInterface, val events: CoreEvents, val origin: String)
