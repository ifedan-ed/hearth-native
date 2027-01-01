package com.danvics.hearth.transfers

import android.app.Notification
import android.content.Context
import android.util.Log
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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * Sends the core's transfers in rounds of [BUDGET_MS] until none is due,
 * for whichever [Host] Android runs them in: the person's own transfer job
 * ([TransferJobService], Android 14 on) or WorkManager ([TransferWorker]).
 * Each round's steps are committed by the core, so a stop at any moment
 * (the system ending the work) loses nothing: the next run goes on.
 */
class TransferRounds(private val context: Context, private val host: Host) {
    /** What runs the rounds, and shows their notification its own way. */
    interface Host {
        /** Before each round, with the transfers as they are ([all]; null
         *  when they cannot be read) and the notification to show for them.
         *  False ends the run here. */
        suspend fun before(all: List<TransferInfo>?, notification: () -> Notification): Boolean

        /** The notification says something new. */
        fun show(notification: Notification)
    }

    enum class End {
        /** Nothing is left to do now. */
        DONE,

        /** Hearth cannot be reached: a network is waited for. */
        OFFLINE,

        /** Hearth answered it could not: to be tried again in a while. */
        LATER,
    }

    suspend fun run(): End {
        val services = (context.applicationContext as HearthApplication).current()
        if (services == null || !services.signedIn()) return End.DONE
        while (true) {
            val all = runCatching { services.hearth.transfers() }.getOrNull()
            if (!host.before(all) { TransferNotice.build(context, notice(services)) }) return End.DONE
            val run = try {
                telling(services) { turn.withLock { services.hearth.runTransfers(BUDGET_MS.toULong(), null) } }
            } catch (e: CoreException.SignedOut) {
                return End.DONE
            } catch (e: CoreException) {
                Log.w(TAG, "transfers", e)
                Diagnostics.record(context, "transfers", "run", e)
                return End.LATER
            }
            Saves.deliver(context, services.hearth)
            if (run.offline) {
                // Waits for a network; catching up wakes the waiting ones.
                Work.catchUp(context)
                return End.OFFLINE
            }
            // Hearth answered it could not (it restarts on a deploy): the
            // work comes back after a while, not when the app opens.
            if (!run.more) return if (run.waiting) End.LATER else End.DONE
        }
    }

    /** The transfers this run has met: what its notification counts. */
    private val seen = mutableSetOf<Long>()

    /** What the notification says now; null when nothing is left. */
    private fun notice(services: CoreServices): TransferNotice? {
        val all = runCatching { services.hearth.transfers() }.getOrNull() ?: return null
        return TransferNotice.of(all, seen, services.events.progress.value)
    }

    /** Runs [round] with the notification kept up to date, once a second
     *  at most (Android drops updates that come faster). */
    private suspend fun <T> telling(services: CoreServices, round: suspend () -> T): T = coroutineScope {
        val news = launch(Dispatchers.Default) {
            var shown: TransferNotice? = null
            merge(services.events.progress.map { }, services.events.transfersChanged).conflate().collect {
                val now = notice(services)
                if (now != null && now != shown) {
                    host.show(TransferNotice.build(context, now))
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

    companion object {
        private const val TAG = "hearth.transfers"

        /** One round's time: well inside an expedited job's first minutes. */
        const val BUDGET_MS = 20_000L

        /** The transfers' one notification, whoever shows it. */
        const val NOTICE_ID = 4201

        /** One round at a time in the app, a catch-up's too: a second one
         *  beside it would find its transfers taken, count itself done and
         *  end, its notification with it, while they still go. */
        val turn = Mutex()

        /** Whether there is anything to send or fetch. */
        fun anyQueued(transfers: List<TransferInfo>): Boolean = transfers.any { it.state == TransferState.QUEUED }
    }
}
