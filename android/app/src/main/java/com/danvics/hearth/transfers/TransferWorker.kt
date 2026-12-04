package com.danvics.hearth.transfers

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.work.CoroutineWorker
import androidx.work.ForegroundInfo
import androidx.work.WorkerParameters
import com.danvics.hearth.R
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.core.CoreException

/**
 * Sends the core's transfers in rounds of [BUDGET_MS] until none is due.
 * Each round's steps are committed by the core, so a stop between rounds
 * (the system ending the work) loses nothing: the next run goes on. A run
 * longer than one round shows the transfers' notification and runs as a
 * data-sync foreground service, which Android lets run on.
 */
class TransferWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val services = (applicationContext as HearthApplication).current()
        if (services == null || !services.signedIn()) return Result.success()
        var rounds = 0
        while (true) {
            val run = try {
                services.hearth.runTransfers(BUDGET_MS.toULong(), null)
            } catch (e: CoreException.SignedOut) {
                return Result.success()
            } catch (e: CoreException) {
                Log.w(TAG, "transfers", e)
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
            if (++rounds == 1) setForeground(getForegroundInfo())
        }
    }

    override suspend fun getForegroundInfo(): ForegroundInfo = foreground(applicationContext)

    companion object {
        private const val TAG = "hearth.transfers"
        /** One round's time: well inside an expedited job's first minutes. */
        const val BUDGET_MS = 20_000L
        private const val CHANNEL = "transfers"
        private const val ID = 4201

        /** The transfers' notification, as a data-sync foreground service. */
        fun foreground(context: Context): ForegroundInfo {
            val nm = context.getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(NotificationChannel(CHANNEL, context.getString(R.string.transfers), NotificationManager.IMPORTANCE_LOW))
            val n = NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_sync)
                .setContentTitle(context.getString(R.string.transfers))
                .setOngoing(true)
                .setProgress(0, 0, true)
                .build()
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
            Result.retry()
        }
    }

    override suspend fun getForegroundInfo(): ForegroundInfo = TransferWorker.foreground(applicationContext)
}
