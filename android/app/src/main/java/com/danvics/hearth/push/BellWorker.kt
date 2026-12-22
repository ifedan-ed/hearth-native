package com.danvics.hearth.push

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.core.CoreException

/** Sends what was done to Hearth's notifications while the app was closed
 *  or Hearth could not be reached, and reads Hearth's list. */
class BellWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val services = (applicationContext as HearthApplication).current()?.takeIf { it.signedIn() } ?: return Result.success()
        return try {
            services.hearth.bellRefresh()
            Result.success()
        } catch (e: CoreException.Offline) {
            Result.retry()
        } catch (e: CoreException) {
            // Signed out, or refused for good: the next open reads the list.
            Result.success()
        }
    }
}
