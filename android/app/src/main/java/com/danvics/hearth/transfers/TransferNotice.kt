package com.danvics.hearth.transfers

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.core.app.NotificationCompat
import com.danvics.hearth.R
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.core.TransferKind
import com.danvics.hearth.core.TransferState
import com.danvics.hearth.shared.R as SharedR
import kotlin.concurrent.thread

/**
 * What the transfers' notification says of a run: the file's name, or how
 * many there are, which way they go, and how far they are together.
 */
data class TransferNotice(
    /** The one file's name; empty when there are more. */
    val name: String,
    /** How many files this run has had so far. */
    val files: Int,
    /** Uploads only (true), downloads only (false), or both (null). */
    val up: Boolean?,
    /** Percent done of all of them, or null while a size is not known. */
    val percent: Int?,
) {
    companion object {
        /**
         * The run's transfers from the core's list: [seen] are the ids met
         * so far in this run, so one that is done still counts and the
         * percentage never goes back. [moving]: bytes done now, newer than
         * the list's. Null with nothing left to send or fetch.
         */
        fun of(all: List<TransferInfo>, seen: MutableSet<Long>, moving: Map<Long, Long>): TransferNotice? {
            val queued = all.filter { it.state == TransferState.QUEUED }
            if (queued.isEmpty()) return null
            queued.forEach { seen += it.id }
            val run = all.filter { it.id in seen && (it.state == TransferState.QUEUED || it.state == TransferState.DONE) }
            val size = run.sumOf { it.size }
            val done = run.sumOf { t ->
                if (t.state == TransferState.DONE) t.size else maxOf(t.done, moving[t.id] ?: 0).coerceIn(0, maxOf(t.size, 0))
            }
            val ways = run.map { it.kind == TransferKind.UPLOAD }.distinct()
            return TransferNotice(
                name = run.singleOrNull()?.name.orEmpty(),
                files = run.size,
                up = ways.singleOrNull(),
                percent = if (size > 0 && run.all { it.size > 0 }) (done * 100 / size).toInt() else null,
            )
        }

        private const val CHANNEL = "transfers"

        /**
         * The notification of [notice] (null: nothing is known yet): its
         * progress, Cancel, and a tap that opens the app. An upload shows
         * at once, as someone has just started it; before Android 14 the
         * rest show only when they last ten seconds.
         */
        fun build(context: Context, notice: TransferNotice?): Notification {
            context.getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CHANNEL, context.getString(R.string.transfers), NotificationManager.IMPORTANCE_LOW),
            )
            val open = PendingIntent.getActivity(
                context, 0, Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE,
            )
            val b = NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_sync)
                .setCategory(NotificationCompat.CATEGORY_PROGRESS)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setContentIntent(open)
            if (notice == null) return b.setContentTitle(context.getString(R.string.transfers)).setProgress(0, 0, true).build()
            val way = context.getString(
                when (notice.up) {
                    true -> R.string.uploading
                    false -> R.string.downloading
                    null -> R.string.transfers
                },
            )
            val cancel = PendingIntent.getBroadcast(context, 0, Intent(context, CancelTransfersReceiver::class.java), PendingIntent.FLAG_IMMUTABLE)
            if (notice.up != false) b.setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            return b
                .setContentTitle(notice.name.ifEmpty { context.resources.getQuantityString(R.plurals.files_n, notice.files, notice.files) })
                .setContentText(if (notice.percent == null) way else context.getString(R.string.transfer_percent, way, notice.percent))
                .setProgress(100, notice.percent ?: 0, notice.percent == null)
                .addAction(0, context.getString(SharedR.string.cancel), cancel)
                .build()
        }
    }
}

/** Cancel on the transfers' notification: every transfer still waiting or
 *  under way is stopped, as Cancel on its row in the app does. */
class CancelTransfersReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val done = goAsync()
        thread {
            try {
                val core = (context.applicationContext as HearthApplication).current()?.hearth ?: return@thread
                for (t in core.transfers()) if (t.state == TransferState.QUEUED) core.cancelTransfer(t.id)
            } catch (e: CoreException) {
                Log.w("hearth.transfers", "cancel", e)
            } finally {
                done.finish()
            }
        }
    }
}
