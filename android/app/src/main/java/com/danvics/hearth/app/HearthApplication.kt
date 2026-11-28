package com.danvics.hearth.app

import android.app.Application
import android.os.Trace
import com.danvics.hearth.BuildConfig
import com.danvics.hearth.core.CoreConfig
import com.danvics.hearth.core.Hearth
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.platform.KeystoreSealer
import com.danvics.hearth.platform.SealedSecretStore
import java.io.File

/**
 * The process: holds the one core (plan 2.2, one per process). It is made
 * by the first activity, with the Hearth that activity's launch names
 * (LaunchOrigin), not in onCreate: nothing is loaded before a screen
 * needs it, and the test builds can point it at the stand-in.
 */
class HearthApplication : Application() {
    private var services: CoreServices? = null

    override fun onCreate() {
        super.onCreate()
        Timings.mark("start-app")
    }

    /** The core, made on first use for [origin]. */
    @Synchronized
    fun services(origin: String): CoreServices {
        services?.let {
            check(it.origin == origin) { "the core talks to ${it.origin}, not $origin" }
            return it
        }
        return create(origin).also { services = it }
    }

    private fun create(origin: String): CoreServices {
        Trace.beginSection("hearth.core.create")
        try {
            val events = CoreEvents()
            // noBackupFilesDir: the store is a cache and the secrets'
            // key cannot travel (the manifest turns backups off too).
            val secrets = SealedSecretStore(File(noBackupFilesDir, "secrets.bin"), KeystoreSealer())
            val config = CoreConfig(
                origin = origin,
                dataDir = File(noBackupFilesDir, "core").path,
                platform = "android",
                build = BuildConfig.VERSION_CODE.toUInt(),
                version = BuildConfig.VERSION_NAME,
            )
            val hearth = Hearth(config, secrets, events)
            Timings.mark("start-core")
            return CoreServices(hearth, events, origin)
        } finally {
            Trace.endSection()
        }
    }
}
