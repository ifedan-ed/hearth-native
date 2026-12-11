package com.danvics.hearth.talk.call

/**
 * Someone else in a call, as the call screen draws them: LiveKit's
 * identity, their name, whether their camera comes, and whether they
 * speak now or when they last did.
 */
data class CallPerson(
    val id: String,
    val name: String,
    val video: Boolean,
    val speaking: Boolean = false,
    val lastSpokeAtMs: Long? = null,
)

/**
 * A group call's grid (CallScreen): pages of [PAGE] people. Everyone
 * keeps their place from one change to the next; whoever speaks (or
 * spoke last) is brought onto the first page in the place of the one
 * there who spoke longest ago, as the web's grid does (web call/stage.ts,
 * arrange), so the speaker is always in view and nobody else moves.
 */
object CallGrid {
    /** People a page: two by two on a phone. */
    const val PAGE = 4

    /** [people] in the order to draw them, [prev] being the ids in their
     *  last order (newcomers go at the end). */
    fun arrange(prev: List<String>, people: List<CallPerson>, size: Int = PAGE): List<CallPerson> {
        val byId = people.associateBy { it.id }
        val seen = prev.toSet()
        val order = (prev.mapNotNull { byId[it] } + people.filter { it.id !in seen }).toMutableList()
        val main = speaker(people) ?: return order
        val at = order.indexOf(main)
        if (at < size) return order
        var out = -1
        for (i in 0 until minOf(size, order.size)) {
            if (order[i].speaking) continue
            if (out < 0 || (order[i].lastSpokeAtMs ?: 0) < (order[out].lastSpokeAtMs ?: 0)) out = i
        }
        if (out < 0) return order
        order[at] = order[out].also { order[out] = order[at] }
        return order
    }

    /** Who the call is about now: the first one speaking, else the one
     *  who spoke last, else nobody (nobody spoke yet). */
    fun speaker(people: List<CallPerson>): CallPerson? =
        people.firstOrNull { it.speaking } ?: people.filter { it.lastSpokeAtMs != null }.maxByOrNull { it.lastSpokeAtMs!! }

    /** The pages of an arranged list. */
    fun pages(order: List<CallPerson>, size: Int = PAGE): List<List<CallPerson>> = order.chunked(size)
}

/**
 * Whether a call's media stopped arriving, said on the call screen as
 * Reconnecting (docs/decisions.md in Hearth, "Talk's calls: what is still
 * weak"): LiveKit's own word comes from its signalling, which a cut stops
 * too, so a short cut showed a frozen picture and no word. The model
 * samples the bytes the call received every [POLL_MS]; when they stand
 * still for [STALL_MS] while something was expected, the call is stalled
 * until they move again. The web's call/stall.ts, the same rule.
 */
class StallWatch {
    private var bytes = -1L
    private var since = 0L

    /** The bytes received so far at [nowMs], null while nothing is
     *  expected (alone, everyone silent with no camera); true while the
     *  media stands still. */
    fun sample(bytes: Long?, nowMs: Long): Boolean {
        if (bytes == null) {
            this.bytes = -1
            return false
        }
        // Any change is media arriving: more, or fewer when a track left
        // the count.
        if (bytes != this.bytes) {
            this.bytes = bytes
            since = nowMs
            return false
        }
        return nowMs - since >= STALL_MS
    }

    companion object {
        const val STALL_MS = 2_500L
        const val POLL_MS = 500L
    }
}

/**
 * How long a phone rings: [RING_FOR_MS], as the web's ring, then it stops
 * by itself whatever else was heard; and a stop for that call (over,
 * answered on another device, declined on another: the push or the live
 * stream, whichever comes first) ends it at once. One ring at a time, as
 * the system's call handling has it. [schedule] runs a block after a
 * delay and gives back what cancels it (a Handler in the app, a list in
 * the tests).
 */
class RingWatch(
    private val schedule: (delayMs: Long, block: () -> Unit) -> () -> Unit,
    private val stop: (callId: Long) -> Unit,
) {
    private var ringing: Long? = null
    private var cancel: (() -> Unit)? = null

    /** [callId] started ringing here. */
    fun started(callId: Long) {
        cancel?.invoke()
        ringing = callId
        cancel = schedule(RING_FOR_MS) { if (ringing == callId) end(callId) }
    }

    /** Word that [callId] stops ringing everywhere: stopped here if it rings. */
    fun stopped(callId: Long) {
        if (ringing == callId) end(callId)
    }

    /** The ring ended here (answered, declined): nothing more to stop. */
    fun done() {
        cancel?.invoke()
        cancel = null
        ringing = null
    }

    private fun end(callId: Long) {
        done()
        stop(callId)
    }

    companion object {
        const val RING_FOR_MS = 45_000L
    }
}
