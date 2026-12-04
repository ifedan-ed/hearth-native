package com.danvics.hearth.tasks

import android.content.Intent
import com.danvics.hearth.links.LinkRoute

/**
 * New task from outside the app: an intent action on the activity,
 * [NEW_TASK], which the launcher's shortcut (res/xml/shortcuts.xml, a
 * long press on Hearth's icon) uses. The shell opens Tasks' Inbox with
 * quick add ready to type in.
 */
object TaskShortcuts {
    /** A new task (also in shortcuts.xml and the manifest). */
    const val NEW_TASK = "com.danvics.hearth.NEW_TASK"

    /** The route an intent asks for, when it is this one. */
    fun routeOf(intent: Intent): LinkRoute? = if (intent.action == NEW_TASK) LinkRoute.NewTask else null
}
