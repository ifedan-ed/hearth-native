package com.danvics.hearth.push

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import kotlin.concurrent.thread

/** One of Hearth's notifications was swiped off the shade, or went with
 *  Clear all: it is read in Hearth ([Notifications.read]). */
class DismissedReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val id = intent.getLongExtra(Notifications.ID, 0)
        if (id <= 0) return
        val done = goAsync()
        thread {
            try {
                Notifications.read(context, id)
            } finally {
                done.finish()
            }
        }
    }
}
