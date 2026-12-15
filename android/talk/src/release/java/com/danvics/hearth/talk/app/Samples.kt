package com.danvics.hearth.talk.app

import android.content.Context
import android.content.Intent

/** The release build has no sample chats (see the test builds' Samples). */
internal object Samples {
    /** The release build puts the system's questions (notifications). */
    const val ASKS = true

    @Suppress("UNUSED_PARAMETER")
    fun of(context: Context, intent: Intent): TalkParts? = null
}
