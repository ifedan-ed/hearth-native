package com.danvics.hearth.platform

import android.content.Context
import android.os.Build
import android.util.Log
import com.danvics.hearth.BuildConfig
import com.danvics.hearth.core.CoreException
import java.time.Instant

/** Where the problems' lines are kept: the app's settings on a device, a
 *  map in the tests. */
interface ProblemStore {
    fun read(): String
    fun write(text: String)
}

/**
 * What went wrong in the app, kept for the person to send (Settings,
 * Report a problem), as Apple's Diagnostics does: when, where (component
 * and operation) and what (the core's error case, HTTP status and words,
 * or an exception's class and message), one line each. Never a file name
 * or a file's content: paths in a message are cut to their first segment.
 * The last [KEEP] are kept.
 *
 * A device's logcat cannot be read from here or asked of the person, so
 * the workers, the Files app's provider and a crash record their own
 * failures.
 */
class ProblemLog(private val store: ProblemStore, private val now: () -> Long = System::currentTimeMillis) {
    /** Records a failure of [component] while doing [operation]. */
    @Synchronized
    fun record(component: String, operation: String, detail: String) {
        val line = listOf(Instant.ofEpochMilli(now()).toString(), flat(component), flat(operation) + ":", flat(detail).take(300)).joinToString(" ")
        store.write((lines() + line).takeLast(KEEP).joinToString("\n"))
    }

    /** The lines kept, oldest first. */
    @Synchronized
    fun lines(): List<String> = store.read().split('\n').filter { it.isNotEmpty() }

    /** The report the person sends: the app's version and device under
     *  [head], then the lines. */
    fun report(head: String): String = (listOf(head) + lines()).joinToString("\n")

    companion object {
        const val KEEP = 30

        /** An error in a line: the core's case with its fields, or the
         *  exception's class and message, with paths cut short. */
        fun describe(e: Throwable): String = when (e) {
            is CoreException.Offline -> "core Offline"
            is CoreException.SignedOut -> "core SignedOut"
            is CoreException.Wiped -> "core Wiped"
            is CoreException.UpdateRequired -> "core UpdateRequired"
            is CoreException.Refused -> "core Refused ${e.status} ${e.code}: ${scrub(e.reason)}"
            is CoreException.Internal -> "core Internal: ${scrub(e.detail)}"
            else -> e.javaClass.name + ": " + scrub(e.message ?: "") + (place(e)?.let { " at $it" } ?: "")
        }

        /** A message with every path cut to its first segment ("/data/…"). */
        fun scrub(text: String): String = PATH.replace(text) { it.groupValues[1] + "/…" }

        /** The first frame in the app's own code: where it went wrong. */
        private fun place(e: Throwable): String? =
            e.stackTrace.firstOrNull { it.className.startsWith("com.danvics.hearth") }?.let { "${it.className.substringAfterLast('.')}.${it.methodName}:${it.lineNumber}" }

        /** One line, whatever the text held. */
        private fun flat(text: String) = text.replace('\n', ' ').replace('\r', ' ')

        private val PATH = Regex("""(/[^/\s:"']+)(/[^\s:"']*)""")
    }
}

/** The app's problem log, in its settings; safe from any thread and from
 *  the workers' and the provider's processes' threads alike. */
object Diagnostics {
    private const val TAG = "hearth.diagnostics"
    private const val PREFS = "diagnostics"
    private const val KEY = "lines"

    private fun log(context: Context) = ProblemLog(object : ProblemStore {
        private val prefs = context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        override fun read() = prefs.getString(KEY, "") ?: ""
        // commit, not apply: a crash's line must be on disk before the process ends.
        override fun write(text: String) { prefs.edit().putString(KEY, text).commit() }
    })

    /** Records [e] met by [component] while doing [operation]; being
     *  offline is a state the screens show, not a problem. */
    fun record(context: Context, component: String, operation: String, e: Throwable) {
        if (e is CoreException.Offline) return
        record(context, component, operation, ProblemLog.describe(e))
    }

    /** Records a failure described in words. */
    fun record(context: Context, component: String, operation: String, detail: String) {
        Log.i(TAG, "$component $operation: $detail")
        try {
            log(context).record(component, operation, detail)
        } catch (e: RuntimeException) {
            Log.w(TAG, "not kept", e)
        }
    }

    /** The report to send: the app, the device and the lines kept. */
    fun report(context: Context): String =
        log(context).report("Hearth ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE}), Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}), ${Build.MANUFACTURER} ${Build.MODEL}")

    /** A crash leaves its line before the system's own handling ends the
     *  process. Set once, when the app starts. */
    fun recordCrashes(context: Context) {
        val before = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, e ->
            record(context, "app", "crash", ProblemLog.describe(e))
            before?.uncaughtException(thread, e)
        }
    }
}
