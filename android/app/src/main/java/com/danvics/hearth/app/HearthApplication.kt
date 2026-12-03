package com.danvics.hearth.app

import android.app.Application
import android.content.Context
import android.os.Build
import android.os.Trace
import android.provider.Settings
import com.danvics.hearth.BuildConfig
import com.danvics.hearth.core.CoreConfig
import com.danvics.hearth.core.Hearth
import com.danvics.hearth.core.paletteOf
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

    /** The secret store, made with the process so it can be read early. */
    private val secrets by lazy { SealedSecretStore(File(noBackupFilesDir, "secrets.bin"), KeystoreSealer()) }

    override fun onCreate() {
        super.onCreate()
        Timings.mark("start-app")
        warmUp()
    }

    /**
     * The cold start's slow first touches, begun on a thread of their own
     * while Android makes the activity (plan 5.4): loading the core's
     * library through JNA, and opening the sealed secrets (a Keystore
     * operation). The activity's own calls then find both done, or wait
     * only for what is left of them. Nothing here talks to Hearth.
     */
    private fun warmUp() {
        Thread({
            paletteOf("")
            secrets.get("session")
            Timings.mark("start-warm")
        }, "hearth-warm-up").start()
    }

    /** The core for whatever no launch names (workers, the documents
     *  provider, the share target): the Hearth last launched; none in a
     *  test build that was never launched. */
    fun current(): CoreServices? = LaunchOrigin.remembered(this)?.let(::services)

    /** The core, made on first use for [origin]; made again for another
     *  server (chosen in the sign-in's Server field, which then recreates
     *  the activity), the previous one let go. */
    @Synchronized
    fun services(origin: String): CoreServices {
        services?.let { if (it.origin == origin) return it }
        return create(origin).also { services = it }
    }

    /** The core for [origin] if it is made already (no waiting, no making). */
    @Synchronized
    fun madeFor(origin: String): CoreServices? = services?.takeIf { it.origin == origin }

    companion object {
        /** The server the app talks to now (the core's, else the one
         *  typed); null before any was typed. */
        fun origin(context: Context): String? =
            (context.applicationContext as HearthApplication).services?.origin ?: LaunchOrigin.remembered(context)
    }

    /** A session is kept on the device (an install from before the
     *  Server field, signed in). */
    fun hasKeptSession(): Boolean = secrets.get("session") != null

    /** The device's name as the person set it (Settings, About), for
     *  conflict copies' names and Hearth's list of app passwords; the
     *  model when there is none. */
    fun deviceName(): String =
        Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL

    private fun create(origin: String): CoreServices {
        Trace.beginSection("hearth.core.create")
        try {
            val events = CoreEvents()
            // noBackupFilesDir: the store is a cache and the secrets'
            // key cannot travel (the manifest turns backups off too).
            val config = CoreConfig(
                origin = origin,
                // A folder for each server: the built-in Hearth keeps "core".
                dataDir = File(noBackupFilesDir, com.danvics.hearth.signin.ServerAddress.folder(origin, BuildConfig.HEARTH_ORIGIN, "core")).path,
                platform = "android",
                build = BuildConfig.VERSION_CODE.toUInt(),
                version = BuildConfig.VERSION_NAME,
                deviceName = deviceName(),
            )
            val hearth = Hearth(config, secrets, events)
            Timings.mark("start-core")
            val services = CoreServices(hearth, events, origin) { key -> com.danvics.hearth.core.Updater(hearth, key, packageName) }
            events.onFolderChanged = { path -> com.danvics.hearth.provider.DocumentsNotify.folder(this, path) }
            // A wiped device: the app deletes its own data (DeviceWipe).
            events.onWiped = { com.danvics.hearth.platform.DeviceWipe.run(this, secrets) }
            // Only on Wi-Fi: the core hears whether the network is metered;
            // kept files held back go once it is not.
            com.danvics.hearth.platform.Metered.watch(this, hearth) { com.danvics.hearth.transfers.Work.transfers(this) }
            return services
        } finally {
            Trace.endSection()
        }
    }
}
