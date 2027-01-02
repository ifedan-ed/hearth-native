package com.danvics.hearth.talk.app

import android.content.Context
import android.content.Intent
import com.danvics.hearth.talk.call.LiveKitEngine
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
    /** A sample direct call is answered after this many ms (a Long extra;
     *  TalkFlowTest's ringback flow); 0: at once. */
    const val ANSWER_AFTER = "hearth.talk.samples.answerAfter"
    /** The sample calls over a real LiveKit, at this address with this
     *  token (ShareScreenTest), and not [SampleCall]'s stills. */
    const val CALL_URL = "hearth.talk.samples.callUrl"
    const val CALL_TOKEN = "hearth.talk.samples.callToken"
    private val TONES = mapOf("Sam Adeyemi" to 0, "Chidi Obi" to 1, "Design team" to 2, "Bisi Lawal" to 3)

    /** The samples, when this launch asks for them. */
    fun of(context: Context, intent: Intent): TalkParts? {
        if (!intent.getBooleanExtra(EXTRA, false)) return null
        val talk = SampleTalk({ name -> file(context, name) }, ZoneId.systemDefault(), long = intent.getIntExtra(EXTRA_LONG, 0))
        val breakout = intent.getIntExtra(BREAKOUT, 0)
        talk.breakoutRoom = breakout
        val callUrl = intent.getStringExtra(CALL_URL)
        if (callUrl != null) {
            talk.callUrl = callUrl
            talk.callToken = intent.getStringExtra(CALL_TOKEN).orEmpty()
        }
        return TalkParts(
            talk, talk.me.name, { file(context, "person_me") },
            newCall = {
                if (callUrl != null) LiveKitEngine(context).let { it to it }
                else SampleCall(context, breakout, { id -> talk.room(id)?.kind == RoomKind.Group }, intent.getLongExtra(ANSWER_AFTER, 0))
                    .let { it to it }
            },
            // The mockups' own tones (data.mjs): SA 0, CO 1, DT 2, BL 3.
            tone = { name -> TONES[name] ?: name.hashCode() },
            recognizer = com.danvics.hearth.talk.samples.SampleRecognizer(),
        )
    }

    /** A sample file copied from the assets into the cache (once): a PNG
     *  unless the name gives its type ("sticker_wave.webp"). */
    private fun file(context: Context, name: String): String? {
        val asset = if ('.' in name) name else "$name.png"
        val out = File(context.cacheDir, "samples/$asset")
        if (!out.exists()) {
            out.parentFile?.mkdirs()
            runCatching { context.assets.open(asset).use { i -> out.outputStream().use { i.copyTo(it) } } }.getOrNull() ?: return null
        }
        return out.path
    }
}
