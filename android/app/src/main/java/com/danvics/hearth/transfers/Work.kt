package com.danvics.hearth.transfers

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import com.danvics.hearth.push.BellWorker
import java.util.concurrent.TimeUnit

/**
 * The background work, through WorkManager, so it goes on with the app
 * closed and comes back after a reboot:
 *   - "transfers": sends the core's queued uploads and downloads
 *     ([TransferWorker]), expedited when it can be, whenever a network is
 *     there; enqueued when a transfer is added, and when the app comes
 *     to the front with none under way (what an ended run left);
 *   - "catch-up": the changes made offline, kept folders listed again and
 *     their files fetched ([CatchUpWorker]); once when the app starts or a
 *     run found Hearth unreachable (it then waits for a network), and
 *     every few hours;
 *   - "bell": what was done to Hearth's notifications with the app closed
 *     or offline ([BellWorker]).
 */
object Work {
    private const val TRANSFERS = "transfers"
    private const val CATCH_UP = "catch-up"
    private const val CATCH_UP_PERIODIC = "catch-up-periodic"
    private const val BELL = "bell"

    private val network = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

    /** Sends the queued transfers now (or as soon as there is a network). */
    fun transfers(context: Context) {
        // A run under way takes the new transfer in its next round; one more
        // run queued after it covers a transfer added at its very end.
        WorkManager.getInstance(context).enqueueUniqueWork(TRANSFERS, ExistingWorkPolicy.APPEND_OR_REPLACE, request())
    }

    /** The app came to the front: a run for what an earlier one left
     *  (Android ended it, or it failed), unless one is under way or waiting. */
    fun resume(context: Context) {
        WorkManager.getInstance(context).enqueueUniqueWork(TRANSFERS, ExistingWorkPolicy.KEEP, request())
    }

    private fun request() = OneTimeWorkRequestBuilder<TransferWorker>()
        .setConstraints(network)
        .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
        .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 10, TimeUnit.SECONDS)
        .build()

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
