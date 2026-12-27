package com.danvics.hearth.transfers

import android.app.NotificationManager
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import android.util.Log
import androidx.work.CoroutineWorker
import androidx.work.ForegroundInfo
import androidx.work.WorkerParameters
import com.danvics.hearth.app.CoreServices
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.core.TransferState
import com.danvics.hearth.platform.Diagnostics
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.launch

/**
 * Sends the core's transfers in rounds of [BUDGET_MS] until none is due.
 * Each round's steps are committed by the core, so a stop between rounds
 * (the system ending the work) loses nothing: the next run goes on.
 *
 * The work asks to be a data-sync foreground service, with the transfers'
 * notification, before its first round (when one is queued), so Android lets it run on when
 * the person leaves the app. Asked only after a round (as it was until
 * build 16), the request came with the app already left, Android refused
 * it (12 and later start no foreground service from the background), the
 * refusal ended the work, and the upload stood still until the app was
 * started anew. A refusal now leaves the work what it was, a job with the
 * time Android gives one, and each later round asks again (the app may be
 * back in front). The notification (TransferNotice) names the file, says how
 * far it is and has Cancel; an upload's shows at once.
 */
class TransferWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val services = (applicationContext as HearthApplication).current()
        if (services == null || !services.signedIn()) return Result.success()
        while (true) {
            // (A list that cannot be read asks, as every round did before.)
            if (runCatching { needsForeground(services.hearth.transfers()) }.getOrDefault(true)) foregroundIfAllowed()
            val run = try {
                telling(services) { services.hearth.runTransfers(BUDGET_MS.toULong(), null) }
            } catch (e: CoreException.SignedOut) {
                return Result.success()
            } catch (e: CoreException) {
                Log.w(TAG, "transfers", e)
                Diagnostics.record(applicationContext, "transfers", "run", e)
                return Result.retry()
            }
            Saves.deliver(applicationContext, services.hearth)
            if (run.offline) {
                // Waits for a network; catching up wakes the waiting ones.
                Work.catchUp(applicationContext)
                return Result.success()
            }
            // Hearth answered it could not (it restarts on a deploy): the
            // work comes back after its backoff, not when the app opens.
            if (!run.more) return if (run.waiting) Result.retry() else Result.success()
        }
    }

    /** Whether this run is a foreground service by now. */
    private var foreground = false

    /** Makes the run a foreground service unless it is one or Android
     *  refuses (the app is not in front): the run then goes on as it is. */
    private suspend fun foregroundIfAllowed() {
        if (foreground) return
        try {
            setForeground(foreground(applicationContext, notice()))
            foreground = true
        } catch (e: IllegalStateException) {
            // ForegroundServiceStartNotAllowedException (API 31) is one.
            Log.i(TAG, "transfers: no foreground service from the background, going on as a job")
            Diagnostics.record(applicationContext, "transfers", "foreground", e)
        }
    }

    /** The transfers this run has met: what its notification counts. */
    private val seen = mutableSetOf<Long>()

    /** What the notification says now; null when nothing is left. */
    private fun notice(): TransferNotice? {
        val services = (applicationContext as HearthApplication).current() ?: return null
        val all = runCatching { services.hearth.transfers() }.getOrNull() ?: return null
        return TransferNotice.of(all, seen, services.events.progress.value)
    }

    /** Runs [round] with the notification kept up to date, once a second
     *  at most (Android drops updates that come faster). */
    private suspend fun <T> telling(services: CoreServices, round: suspend () -> T): T = coroutineScope {
        val news = launch(Dispatchers.Default) {
            val nm = applicationContext.getSystemService(NotificationManager::class.java)
            var shown: TransferNotice? = null
            merge(services.events.progress.map { }, services.events.transfersChanged).conflate().collect {
                val now = notice()
                if (foreground && now != null && now != shown) {
                    nm.notify(ID, TransferNotice.build(applicationContext, now))
                    shown = now
                }
                delay(1_000)
            }
        }
        try {
            round()
        } finally {
            news.cancelAndJoin()
        }
    }

    override suspend fun getForegroundInfo(): ForegroundInfo = foreground(applicationContext, notice())

    companion object {
        private const val TAG = "hearth.transfers"

        /**
         * Whether a round has anything to send or fetch, and so is worth a
         * foreground service. A run with nothing queued (one appended after
         * a transfer that is already done) stays a job: as a foreground
         * service it ended at once, and WorkManager stopped the service
         * while Android still waited for the next run's start of it, which
         * crashed the app (ForegroundServiceDidNotStartInTimeException, the
         * live walk, 2026-12-09: the app gone at its next start).
         */
        fun needsForeground(transfers: List<TransferInfo>): Boolean = transfers.any { it.state == TransferState.QUEUED }
        /** One round's time: well inside an expedited job's first minutes. */
        const val BUDGET_MS = 20_000L
        private const val ID = 4201

        /** The transfers' notification, as a data-sync foreground service. */
        fun foreground(context: Context, notice: TransferNotice?): ForegroundInfo {
            val n = TransferNotice.build(context, notice)
            return if (Build.VERSION.SDK_INT >= 29) ForegroundInfo(ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else ForegroundInfo(ID, n)
        }
    }
}

/** Catches up with Hearth (changes made offline, kept folders), then the
 *  transfers that follows from it. */
class CatchUpWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val services = (applicationContext as HearthApplication).current()
        if (services == null || !services.signedIn()) return Result.success()
        return try {
            val run = services.hearth.catchUp(TransferWorker.BUDGET_MS.toULong())
            Saves.deliver(applicationContext, services.hearth)
            if (run.more) Work.transfers(applicationContext)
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

    override suspend fun getForegroundInfo(): ForegroundInfo = TransferWorker.foreground(applicationContext, null)
}
