package com.danvics.hearth.updates

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import java.io.File

/**
 * The system's installer (PackageInstaller, a session): the checked APK is
 * written into a session and committed; the system answers on
 * [InstallStatusReceiver] that it needs the person, and its confirmation
 * screen is shown. Android installs it only over an app signed with the
 * same key, and the app needs REQUEST_INSTALL_PACKAGES (the system's
 * screen asks the person to allow this app to install apps the first
 * time).
 */
class SystemInstaller(private val context: Context) : Installer {
    override fun install(path: String) {
        val file = File(path)
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(context.packageName)
            setSize(file.length())
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                // Never without the person: the confirmation always shows.
                setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED)
            }
        }
        val id = installer.createSession(params)
        installer.openSession(id).use { session ->
            session.openWrite("hearth.apk", 0, file.length()).use { out ->
                file.inputStream().use { it.copyTo(out, 1 shl 20) }
                session.fsync(out)
            }
            val status = Intent(context, InstallStatusReceiver::class.java).setPackage(context.packageName)
            // Mutable: the system writes the status and its screen's intent in.
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0)
            session.commit(PendingIntent.getBroadcast(context, id, status, flags).intentSender)
        }
    }

    /** How installations end, for the model (a cancelled one is offered again). */
    object Ended {
        private val ended = MutableSharedFlow<Int>(extraBufferCapacity = 4)

        /** The system's final status of each installation that did not succeed. */
        val events: SharedFlow<Int> = ended.asSharedFlow()

        internal fun report(status: Int) {
            ended.tryEmit(status)
        }
    }
}

/**
 * The system's answers about an installation. Pending user action: its
 * confirmation screen is started (the app is in front, as the person has
 * just tapped Update). Success replaces the app, so this process ends;
 * anything else is reported to the model.
 */
class InstallStatusReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION") intent.getParcelableExtra(Intent.EXTRA_INTENT)
                }
                if (confirm == null) {
                    SystemInstaller.Ended.report(PackageInstaller.STATUS_FAILURE)
                    return
                }
                context.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
            PackageInstaller.STATUS_SUCCESS -> Unit
            else -> {
                Log.w("hearth.update", "install ended: $status ${intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)}")
                SystemInstaller.Ended.report(status)
            }
        }
    }
}

/**
 * Whether this install takes updates from Hearth (docs/decisions.md,
 * "In-app updates"): one explicit rule, the installer package name. An
 * app Google Play installed is updated by Play only (Play's policy, and
 * Play's own key); any other install (the APK from Hearth, adb) has the
 * updater.
 */
object Distribution {
    /** Google Play's installer package. */
    const val PLAY = "com.android.vending"

    /** Whether the updater is on for this install. */
    fun updatesOn(context: Context): Boolean = updatesFor(installer(context))

    /** The rule itself: on unless Play installed the app. */
    fun updatesFor(installer: String?): Boolean = installer != PLAY

    /** The package that installed this app (null for adb or unknown). */
    private fun installer(context: Context): String? = try {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            context.packageManager.getInstallSourceInfo(context.packageName).installingPackageName
        } else {
            @Suppress("DEPRECATION") context.packageManager.getInstallerPackageName(context.packageName)
        }
    } catch (e: android.content.pm.PackageManager.NameNotFoundException) {
        null
    }
}
