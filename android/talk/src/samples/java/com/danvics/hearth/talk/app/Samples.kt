package com.danvics.hearth.talk.app

import android.content.Context
import android.content.Intent
import com.danvics.hearth.talk.model.RoomKind
import com.danvics.hearth.talk.samples.SampleCall
import com.danvics.hearth.talk.samples.SampleTalk
import java.io.File
import java.time.ZoneId

/**
 * The test builds' sample chats (debug and benchmark; the release build's
 * Samples has none): a launch with the `hearth.talk.samples` extra opens
 * Hearth Talk signed in as the mockups' person over [SampleTalk], with no
 * Hearth, and its calls over [SampleCall]. The UI tests and their
 * screenshots use it until the stand-in serves Talk.
 */
internal object Samples {
    /** The test builds put none of the system's questions (notifications):
     *  the dialog would stand over the flows' screens. */
    const val ASKS = false

    const val EXTRA = "hearth.talk.samples"
    /** With [EXTRA]: also a chat of this many messages (SampleTalk.LONG_ROOM),
     *  for the scrolling measurements. */
    const val EXTRA_LONG = "hearth.talk.samples.long"
    /** The breakout room a sample call is placed in (an Int extra;
     *  TalkFlowTest's breakout flow), with the web's board there. */
    const val BREAKOUT = "hearth.talk.samples.breakout"
    private val TONES = mapOf("Sam Adeyemi" to 0, "Chidi Obi" to 1, "Design team" to 2, "Bisi Lawal" to 3)

    /** The samples, when this launch asks for them. */
    fun of(context: Context, intent: Intent): TalkParts? {
        if (!intent.getBooleanExtra(EXTRA, false)) return null
        val talk = SampleTalk({ name -> file(context, name) }, ZoneId.systemDefault(), long = intent.getIntExtra(EXTRA_LONG, 0))
        val breakout = intent.getIntExtra(BREAKOUT, 0)
        talk.breakoutRoom = breakout
        return TalkParts(
            talk, talk.me.name, { file(context, "person_me") },
            newCall = { SampleCall(context, breakout) { id -> talk.room(id)?.kind == RoomKind.Group }.let { it to it } },
            // The mockups' own tones (data.mjs): SA 0, CO 1, DT 2, BL 3.
            tone = { name -> TONES[name] ?: name.hashCode() },
        )
    }

    /** A sample picture copied from the assets into the cache (once). */
    private fun file(context: Context, name: String): String? {
        val out = File(context.cacheDir, "samples/$name.png")
        if (!out.exists()) {
            out.parentFile?.mkdirs()
            runCatching { context.assets.open("$name.png").use { i -> out.outputStream().use { i.copyTo(it) } } }.getOrNull() ?: return null
        }
        return out.path
    }
}
