package com.danvics.hearth.transfers

import android.content.Context
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.workDataOf
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.push.BellWorker
import java.util.concurrent.TimeUnit

/**
 * The background work, which goes on with the app closed and comes back
 * after a reboot. What the person starts is, on Android 14 and later, a
 * job of its own ([TransferJobService]); the rest goes through WorkManager:
 *   - "transfers": sends the core's queued uploads and downloads
 *     ([TransferWorker]), expedited when it can be, whenever a network is
 *     there; enqueued when a transfer is added (before Android 14, or when
 *     Android refuses the job), and when the app comes to the front with
 *     none under way (what an ended run left);
 *   - "catch-up": the changes made offline, kept folders listed again and
 *     their files fetched ([CatchUpWorker]); once when the app starts or a
 *     run found Hearth unreachable (it then waits for a network), and
 *     every few hours;
 *   - "bell": Hearth's notifications swiped off the shade, read in Hearth
 *     ([BellWorker]).
 */
object Work {
    private const val TRANSFERS = "transfers"
    private const val CATCH_UP = "catch-up"
    private const val CATCH_UP_PERIODIC = "catch-up-periodic"
    private const val BELL = "bell"

    /** The first wait before a failed run is tried again. */
    private const val BACKOFF_S = 10L

    private val network = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

    /** Sends the queued transfers now (or as soon as there is a network):
     *  the person has just started one. */
    fun transfers(context: Context) {
        if (TransferWorker.JOBS && asJob(context)) return
        follow(context)
    }

    /** The person's job sends them: the one under way, or a new one.
     *  Nothing queued (the last one cancelled) needs none. */
    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private fun asJob(context: Context): Boolean {
        if (TransferJobService.join()) return true
        val core = (context.applicationContext as HearthApplication).current()?.hearth ?: return false
        val all = runCatching { core.transfers() }.getOrNull() ?: return false
        return TransferRounds.anyQueued(all) && TransferJobService.schedule(context, all)
    }

    /** Sends the queued transfers in ordinary work: those that follow from
     *  something else (kept folders, changes made offline, Wi-Fi back). */
    fun follow(context: Context) {
        if (TransferWorker.JOBS && TransferJobService.join()) return
        // A run under way takes the new transfer in its next round; one more
        // run queued after it covers a transfer added at its very end.
        WorkManager.getInstance(context).enqueueUniqueWork(TRANSFERS, ExistingWorkPolicy.APPEND_OR_REPLACE, request().build())
    }

    /** Hearth could not take them now: ordinary work tries again in a
     *  while, then after longer and longer. */
    fun later(context: Context) {
        val again = request().setInputData(workDataOf(TransferWorker.LATER to true)).setInitialDelay(BACKOFF_S, TimeUnit.SECONDS).build()
        WorkManager.getInstance(context).enqueueUniqueWork(TRANSFERS, ExistingWorkPolicy.APPEND_OR_REPLACE, again)
    }

    /** The app came to the front: a run for what an earlier one left
     *  (Android ended it, or it failed), unless one is under way or waiting. */
    fun resume(context: Context) {
        if (TransferWorker.JOBS && TransferJobService.join()) return
        WorkManager.getInstance(context).enqueueUniqueWork(TRANSFERS, ExistingWorkPolicy.KEEP, request().build())
    }

    /** The person's job has begun: it does what ordinary runs were to. */
    fun endOrdinary(context: Context) {
        WorkManager.getInstance(context).cancelUniqueWork(TRANSFERS)
    }

    private fun request() = OneTimeWorkRequestBuilder<TransferWorker>()
        .setConstraints(network)
        .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
        .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, BACKOFF_S, TimeUnit.SECONDS)

    /** Brings the device up to date with Hearth when a network is there. */
    fun catchUp(context: Context) {
        val wm = WorkManager.getInstance(context)
        val once = OneTimeWorkRequestBuilder<CatchUpWorker>().setConstraints(network).build()
        // After one under way, not instead of it: what changed since it
        // started is caught up too.
        wm.enqueueUniqueWork(CATCH_UP, ExistingWorkPolicy.APPEND_OR_REPLACE, once)
        val periodic = PeriodicWorkRequestBuilder<CatchUpWorker>(4, TimeUnit.HOURS).setConstraints(network).build()
        wm.enqueueUniquePeriodicWork(CATCH_UP_PERIODIC, ExistingPeriodicWorkPolicy.KEEP, periodic)
    }

    /** Sends what waits for Hearth in the bell. A moment later, begun again
     *  at each call: Clear all says so once for every notification, and one
     *  sending takes them all (a change is let go only once Hearth has it). */
    fun bell(context: Context) {
        val work = OneTimeWorkRequestBuilder<BellWorker>()
            .setConstraints(network)
            .setInitialDelay(1, TimeUnit.SECONDS)
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 10, TimeUnit.SECONDS)
            .build()
        WorkManager.getInstance(context).enqueueUniqueWork(BELL, ExistingWorkPolicy.REPLACE, work)
    }
}
