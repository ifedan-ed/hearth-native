package com.danvics.hearth.transfers

import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import android.util.Log
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import androidx.work.CoroutineWorker
import androidx.work.ForegroundInfo
import androidx.work.WorkerParameters
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.core.TransferKind
import com.danvics.hearth.core.TransferState
import com.danvics.hearth.platform.Diagnostics
import kotlinx.coroutines.sync.withLock

/**
 * The transfers' rounds ([TransferRounds]) as WorkManager's work.
 *
 * Android 14 and later: an ordinary job without a notification, for what
 * the person did not just start and for what Android refused as a job of
 * the person's ([TransferJobService]). It is never a foreground service
 * there: the app does not hold the permission Android 14 asks for one, and
 * the attempt would throw. Uploads it finds queued it hands to the person's
 * job, asked before each round, as the app may be back in front.
 *
 * Before Android 14: the work asks to be a data-sync foreground service,
 * with the transfers' notification, before its first round (when one is
 * queued), so Android lets it run on when the person leaves the app. Asked
 * only after a round (as it was until build 16), the request came with the
 * app already left, Android refused it (12 and later start no foreground
 * service from the background), the refusal ended the work, and the upload
 * stood still until the app was started anew. A refusal now leaves the work
 * what it was, a job with the time Android gives one, and each later round
 * asks again (the app may be back in front). The notification
 * (TransferNotice) names the file, says how far it is and has Cancel; an
 * upload's shows at once.
 */
class TransferWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params), TransferRounds.Host {
    override suspend fun doWork(): Result {
        // The person's job is under way: it sends these too.
        if (JOBS && TransferJobService.join()) return Result.success()
        return when (TransferRounds(applicationContext, this).run()) {
            TransferRounds.End.LATER -> Result.retry()
            else -> Result.success()
        }
    }

    /** Whether this run is a foreground service by now. */
    private var foreground = false

    /**
     * A run with nothing queued (one appended after a transfer that is
     * already done) stays a job: as a foreground service it ended at once,
     * and WorkManager stopped the service while Android still waited for
     * the next run's start of it, which crashed the app
     * (ForegroundServiceDidNotStartInTimeException, the live walk,
     * 2026-12-09: the app gone at its next start). A list that cannot be
     * read asks.
     */
    override suspend fun before(all: List<TransferInfo>?, notification: () -> Notification): Boolean {
        if (JOBS) {
            val hand = !retry && all != null && handOver(all)
            retry = false
            return !hand
        }
        if (all == null || TransferRounds.anyQueued(all)) foregroundIfAllowed(notification)
        return true
    }

    override fun show(notification: Notification) {
        if (foreground) applicationContext.getSystemService(NotificationManager::class.java).notify(TransferRounds.NOTICE_ID, notification)
    }

    /** Whether this run tries again after Hearth could not take them: its
     *  first round stays here, so with Hearth still away the waits grow
     *  (a job begun anew each time would start them over). */
    private var retry = runAttemptCount > 0 || inputData.getBoolean(LATER, false)

    /** Uploads are always the person's; a download left over may be a kept
     *  folder's, and goes on as it is. */
    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private fun handOver(all: List<TransferInfo>): Boolean =
        all.any { it.kind == TransferKind.UPLOAD && it.state == TransferState.QUEUED } && TransferJobService.schedule(applicationContext, all)

    /** Makes the run a foreground service unless it is one or Android
     *  refuses (the app is not in front): the run then goes on as it is. */
    private suspend fun foregroundIfAllowed(notification: () -> Notification) {
        if (foreground) return
        try {
            setForeground(info(notification()))
            foreground = true
        } catch (e: IllegalStateException) {
            // ForegroundServiceStartNotAllowedException (API 31) is one.
            Log.i(TAG, "transfers: no foreground service from the background, going on as a job")
            Diagnostics.record(applicationContext, "transfers", "foreground", e)
        }
    }

    /** Asked by WorkManager for expedited work before Android 12 only. */
    override suspend fun getForegroundInfo(): ForegroundInfo = info(TransferNotice.build(applicationContext, null))

    /** The notification, as a data-sync foreground service. */
    private fun info(n: Notification) = ForegroundInfo(TransferRounds.NOTICE_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)

    companion object {
        private const val TAG = "hearth.transfers"

        /** Android has jobs of the person's own (14 and later). */
        @get:ChecksSdkIntAtLeast(api = Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
        val JOBS: Boolean get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE

        /** Input: the run comes after one Hearth could not take. */
        const val LATER = "later"
    }
}

/** Catches up with Hearth (changes made offline, kept folders), then the
 *  transfers that follows from it. */
class CatchUpWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val services = (applicationContext as HearthApplication).current()
        if (services == null || !services.signedIn()) return Result.success()
        return try {
            val run = TransferRounds.turn.withLock { services.hearth.catchUp(TransferRounds.BUDGET_MS.toULong()) }
            Saves.deliver(applicationContext, services.hearth)
            if (run.more) Work.follow(applicationContext)
            if (run.offline) Result.retry() else Result.success()
        } catch (e: CoreException.Offline) {
            Result.retry()
        } catch (e: CoreException.SignedOut) {
            Result.success()
        } catch (e: CoreException) {
            Log.w("hearth.catch-up", "catch up", e)
            Diagnostics.record(applicationContext, "catch-up", "run", e)
            Result.retry()
        }
    }
}
