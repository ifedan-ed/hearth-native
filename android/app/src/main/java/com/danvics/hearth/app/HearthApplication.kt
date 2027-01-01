package com.danvics.hearth.app

import android.app.Application
import android.content.Context
import android.os.Trace
import com.danvics.hearth.BuildConfig
import com.danvics.hearth.core.paletteOf
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.platform.KeystoreSealer
import com.danvics.hearth.platform.SealedSecretStore
import com.danvics.hearth.platform.pushIsForHere
import java.io.File
import kotlinx.coroutines.launch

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

    /** Firebase's values of this build (hearth.push). */
    private val pushSettings = com.danvics.hearth.platform.Push.Settings(
        BuildConfig.PUSH_APP_ID, BuildConfig.PUSH_API_KEY, BuildConfig.PUSH_PROJECT_ID, BuildConfig.PUSH_SENDER_ID,
    )

    override fun onCreate() {
        super.onCreate()
        Timings.mark("start-app")
        // A crash leaves its line for Report a problem.
        com.danvics.hearth.platform.Diagnostics.recordCrashes(this)
        // Push, before anything else of Firebase runs (a push starts the
        // process at its messaging service): set up from the build's
        // values; a build without them has none.
        if (com.danvics.hearth.platform.Push.start(this, pushSettings)) com.danvics.hearth.push.Notifications.channel(this)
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
        services?.let {
            if (it.origin == origin) return it
            // The core let go keeps no live connection open.
            it.hearth.liveFront(false)
        }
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

    /** A push's [data] is for whoever is signed in ([pushIsForHere]). */
    fun takesPush(data: Map<String, String>): Boolean = pushIsForHere(secrets, data)

    /** The device's name (Cores.deviceName). */
    fun deviceName(): String = Cores.deviceName(this)

    private fun create(origin: String): CoreServices {
        Trace.beginSection("hearth.core.create")
        try {
            val events = CoreEvents()
            val hearth = Cores.make(this, origin, BuildConfig.HEARTH_ORIGIN, BuildConfig.VERSION_CODE, BuildConfig.VERSION_NAME, secrets, events)
            Timings.mark("start-core")
            val services = CoreServices(hearth, events, origin)
            events.onFolderChanged = { path -> com.danvics.hearth.provider.DocumentsNotify.folder(this, path) }
            // The shade follows the bell for the whole process, a screen
            // shown or not: after every change of Hearth's notifications
            // on the device, what Android still shows of ones read or
            // gone is taken off (Notifications.follow).
            services.bell.work.launch {
                services.bell.changed.collect { com.danvics.hearth.push.Notifications.follow(this@HearthApplication, hearth) }
            }
            // Hearth ended the session, a screen shown or not (a worker heard
            // of it): the shade and the rest of the person's go now.
            services.bell.work.launch(kotlinx.coroutines.Dispatchers.IO) {
                events.signedOut.collect { com.danvics.hearth.platform.SessionEnd.run(this@HearthApplication) }
            }
            // A wiped device: the app deletes its own data (DeviceWipe).
            events.onWiped = { com.danvics.hearth.platform.DeviceWipe.run(this, secrets) }
            // Only on Wi-Fi: the core hears whether the network is metered;
            // kept files held back go once it is not.
            com.danvics.hearth.platform.Metered.watch(this, hearth) { com.danvics.hearth.transfers.Work.follow(this) }
            // Contacts and calendars: a change on Hearth heard while the app
            // is in front has the system's adapters sync now (otherwise they
            // sync every hour).
            hearth.liveObserve(object : com.danvics.hearth.core.LiveObserver {
                override fun pimChanged() {
                    val app = this@HearthApplication
                    com.danvics.hearth.accounts.SystemAccount.find(app)?.let { com.danvics.hearth.accounts.SystemAccount.syncChanged(app, it) }
                }
            })
            return services
        } finally {
            Trace.endSection()
        }
    }
}
