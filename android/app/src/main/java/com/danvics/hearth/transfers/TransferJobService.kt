package com.danvics.hearth.transfers

import android.annotation.SuppressLint
import android.app.Notification
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Build
import android.util.Log
import androidx.annotation.RequiresApi
import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.core.TransferKind
import com.danvics.hearth.core.TransferState
import com.danvics.hearth.platform.Diagnostics
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * The person's transfers on Android 14 and later: a user-initiated data
 * transfer job, which Android lets run on, with its notification, when the
 * person leaves the app. There is one at most; it sends whatever is queued
 * ([TransferRounds]), so a transfer added meanwhile joins it ([join]).
 * Android takes such a job only while the app is on screen: [Work] has the
 * way for the rest.
 */
@SuppressLint("SpecifyJobSchedulerIdRange") // Its ids are in a NAMESPACE of their own.
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class TransferJobService : JobService() {
    private var work: Job? = null

    override fun onStartJob(params: JobParameters): Boolean {
        started(params)
        // What an ordinary run was doing, this one does.
        Work.endOrdinary(this)
        work = CoroutineScope(Dispatchers.Default).launch {
            val rounds = TransferRounds(applicationContext, host(params))
            var end: TransferRounds.End
            do {
                end = try {
                    rounds.run()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Log.w(TAG, "transfers", e)
                    Diagnostics.record(applicationContext, "transfers", "job", e)
                    TransferRounds.End.DONE
                }
            } while (!over(params, end))
            if (end == TransferRounds.End.LATER) Work.later(applicationContext)
            // Offline, Android keeps the job until there is a network.
            jobFinished(params, end == TransferRounds.End.OFFLINE)
        }
        return true
    }

    /** Android ends the job (no network any more, its time is up): it comes
     *  back when it can, unless the person was the one who stopped it. */
    override fun onStopJob(params: JobParameters): Boolean {
        stopped(params)
        work?.cancel()
        return params.stopReason != JobParameters.STOP_REASON_USER
    }

    private fun host(params: JobParameters) = object : TransferRounds.Host {
        private var shown = false

        override suspend fun before(all: List<TransferInfo>?, notification: () -> Notification): Boolean {
            // Everything cancelled before the job began: nothing to show.
            if (!shown && all != null && !TransferRounds.anyQueued(all)) return false
            if (!shown) show(notification())
            shown = true
            if (all != null) bytes(all).let { updateEstimatedNetworkBytes(params, it.down, it.up) }
            return true
        }

        override fun show(notification: Notification) =
            setNotification(params, TransferRounds.NOTICE_ID, notification, JOB_END_NOTIFICATION_POLICY_REMOVE)
    }

    /** Bytes still to fetch and to send. */
    internal data class Bytes(val down: Long, val up: Long)

    companion object {
        private const val TAG = "hearth.transfers"
        internal const val JOB_ID = 1

        /** The job's own space of ids, apart from the libraries' jobs. */
        internal const val NAMESPACE = "transfers"

        /** The job under way, and whether a transfer was added since its
         *  last look at what is queued. */
        private var running: JobParameters? = null
        private var added = false

        /** Has the job under way send what is queued now too; false when
         *  none is under way. */
        @Synchronized
        fun join(): Boolean = (running != null).also { if (it) added = true }

        @Synchronized
        private fun started(params: JobParameters) {
            running = params
            added = false
        }

        @Synchronized
        private fun stopped(params: JobParameters) {
            if (running === params) running = null
        }

        /** Whether the job ends with [end]: not when a transfer was added
         *  as it came to its end. */
        @Synchronized
        private fun over(params: JobParameters, end: TransferRounds.End): Boolean {
            if (running === params && added && end == TransferRounds.End.DONE) {
                added = false
                return false
            }
            stopped(params)
            return true
        }

        /** Asks Android for the job, for the transfers [all]; false when it
         *  refuses (the app is not on screen, or the person took the
         *  permission away). */
        fun schedule(context: Context, all: List<TransferInfo>): Boolean = try {
            val bytes = bytes(all)
            val job = JobInfo.Builder(JOB_ID, ComponentName(context, TransferJobService::class.java))
                .setUserInitiated(true)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setEstimatedNetworkBytes(bytes.down, bytes.up)
                .setPersisted(true)
                .build()
            val taken = jobs(context).schedule(job) == JobScheduler.RESULT_SUCCESS
            if (!taken) Log.i(TAG, "transfers: no job of the person's now, going on as ordinary work")
            taken
        } catch (e: RuntimeException) {
            Log.w(TAG, "transfers: the job was refused", e)
            Diagnostics.record(context, "transfers", "job", e)
            false
        }

        /** The job goes, under way or waiting (the device was wiped). */
        fun cancel(context: Context) = jobs(context).cancelAll()

        private fun jobs(context: Context): JobScheduler = context.getSystemService(JobScheduler::class.java).forNamespace(NAMESPACE)

        internal fun bytes(all: List<TransferInfo>): Bytes {
            val left = all.filter { it.state == TransferState.QUEUED }
                .groupBy({ it.kind }, { (it.size - it.done).coerceAtLeast(0) })
            return Bytes(left[TransferKind.DOWNLOAD].orEmpty().sum(), left[TransferKind.UPLOAD].orEmpty().sum())
        }
    }
}
