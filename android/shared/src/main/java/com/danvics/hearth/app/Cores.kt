package com.danvics.hearth.app

import android.content.Context
import android.os.Build
import android.provider.Settings
import com.danvics.hearth.core.CoreConfig
import com.danvics.hearth.core.CoreObserver
import com.danvics.hearth.core.Hearth
import com.danvics.hearth.core.SecretStore
import com.danvics.hearth.signin.ServerAddress
import java.io.File

/**
 * Making the process's core, the same way in Hearth and Hearth Talk: one
 * data folder per server under the app's no-backup files (the store is a
 * cache and the secrets' key cannot travel), the device's name, and the
 * app's own build and version, which Hearth checks.
 */
object Cores {
    /**
     * The core for [origin]. [builtIn] is the app's built-in Hearth, whose
     * folder keeps the name "core" (installs from before the Server field).
     */
    fun make(
        context: Context,
        origin: String,
        builtIn: String,
        build: Int,
        version: String,
        secrets: SecretStore,
        observer: CoreObserver,
    ): Hearth {
        val config = CoreConfig(
            origin = origin,
            dataDir = File(context.noBackupFilesDir, ServerAddress.folder(origin, builtIn, "core")).path,
            platform = "android",
            build = build.toUInt(),
            version = version,
            deviceName = deviceName(context),
        )
        return Hearth(config, secrets, observer)
    }

    /** The device's name as the person set it (Settings, About), for
     *  conflict copies' names and Hearth's list of devices; the model when
     *  there is none. */
    fun deviceName(context: Context): String =
        Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL
}
