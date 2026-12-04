package com.danvics.hearth.app

import android.os.Process
import android.os.SystemClock
import android.os.Trace
import android.util.Log
import java.util.concurrent.ConcurrentHashMap

/**
 * The app's own trace markers for the speed budgets (plan 5.4): each span
 * is a system trace section (seen in Perfetto) and a log line
 * `hearth.timing: <name> <ms>` the emulator lane reads; the last value of
 * each is kept for the instrumented tests' budget checks.
 */
object Timings {
    private const val TAG = "hearth.timing"

    /** Sign-in's password sent to Home showing its recent files. */
    const val SIGN_IN = "signin-to-home"

    /** A tap on a place in the navigation to its first frame. */
    fun tab(key: String) = "tab $key"

    /** A web place's first visit to its page's first paint. */
    fun webPaint(key: String) = "web-first-paint $key"

    /** A file's open asked to the file ready on the device. */
    const val OPEN_FILE = "open-file"

    /** A row's thumbnail asked to decoded. */
    const val THUMB = "thumb"
    private val started = ConcurrentHashMap<String, Long>()
    private val last = ConcurrentHashMap<String, Double>()

    /** Starts the span [name] now. */
    fun start(name: String) {
        started[name] = SystemClock.elapsedRealtimeNanos()
        Trace.beginAsyncSection(name, 0)
    }

    /** Forgets the span [name] without ending it (it can no longer end:
     *  its screen went). */
    fun drop(name: String) {
        if (started.remove(name) != null) Trace.endAsyncSection(name, 0)
    }

    /** Ends the span [name], if it was started and not ended yet. */
    fun end(name: String) {
        val t0 = started.remove(name) ?: return
        Trace.endAsyncSection(name, 0)
        val ms = (SystemClock.elapsedRealtimeNanos() - t0) / 1e6
        last[name] = ms
        Log.i(TAG, "$name ${"%.1f".format(ms)}")
    }

    /**
     * Logs how far into the running span [name] the step [label] came,
     * as `<name> @<label> <ms>` (the span goes on): an open taken apart.
     */
    fun step(name: String, label: String) {
        val t0 = started[name] ?: return
        val ms = (SystemClock.elapsedRealtimeNanos() - t0) / 1e6
        last["$name @$label"] = ms
        Log.i(TAG, "$name @$label ${"%.1f".format(ms)}")
    }

    private val marked = ConcurrentHashMap.newKeySet<String>()

    /**
     * Marks [name] once per process: the time since the process started
     * (the cold start's parts: the app, the core, the kept session, the
     * first rows), logged as `<name> +<ms>`.
     */
    fun mark(name: String) {
        if (!marked.add(name)) return
        val ms = SystemClock.uptimeMillis() - Process.getStartUptimeMillis()
        last[name] = ms.toDouble()
        Log.i(TAG, "$name +$ms")
    }

    /** The last measured length of [name], in milliseconds. */
    fun last(name: String): Double? = last[name]
}
