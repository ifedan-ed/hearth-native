package com.danvics.hearth.talk

import com.danvics.hearth.talk.call.callReconnectPolicy
import io.livekit.android.room.network.ReconnectContext
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

class CallReconnectTest {
    @Test fun retry_after_network_returns_without_exhausting_the_call_window() {
        // Offline attempts can fail immediately. Even then the SDK's 30
        // attempts must last through a long outage, not just a handoff.
        var elapsed = Duration.ZERO
        val attempts = (0 until 30).mapNotNull { count ->
            val wait = callReconnectPolicy.getNextRetryDelay(ReconnectContext(count, elapsed))
                ?: return@mapNotNull null
            elapsed += wait
            elapsed
        }
        assertTrue(attempts.first() < 1.seconds)
        for (outage in 1..55) {
            val next = attempts.first { it > outage.seconds }
            assertTrue("network back at $outage s", next - outage.seconds <= 3.seconds)
        }
        assertNull(callReconnectPolicy.getNextRetryDelay(ReconnectContext(3, 61.seconds)))
    }
}
