package com.danvics.hearth.updates

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.Update
import com.danvics.hearth.core.Updater
import com.danvics.hearth.core.UpdaterInterface
import com.danvics.hearth.testCore
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

/**
 * The updater through the model and the real core (its bindings) against
 * the stand-in's signed releases: an offered build reaches the installer
 * only once checked; a refused offer is no update; a file that is not the
 * signed one never reaches the installer. The core's own tests cover
 * every refusal (core/crates/updates, core/crates/standin/tests/updates.rs).
 */
class UpdateModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    /** The paths handed to the system's installer. */
    private val installed = mutableListOf<String>()

    private suspend fun model(s: StandIn): UpdateModel {
        val core = testCore(s.origin, tmp.root)
        core.signIn("demo", "demo")
        val updater = Updater(core, s.releaseKey(), "com.danvics.hearth")
        return UpdateModel(updater, { installed += it }, File(tmp.root, "updates").path)
    }

    @Test
    fun aSignedNewerBuildIsCheckedThenInstalled() = runBlocking {
        StandIn().use { s ->
            s.offer("good", 10)
            val m = model(s)
            m.check()
            val offered = withTimeout(10_000) { m.update.first { it is UpdateState.Available } } as UpdateState.Available
            assertEquals("9.9.9", offered.update.version)
            assertEquals(10uL, offered.update.build)
            m.install()
            withTimeout(10_000) { m.update.first { it is UpdateState.Installing } }
            assertEquals(1, installed.size)
            assertEquals("stand-in Android build", File(installed[0]).readText())
            // The system's installer was cancelled: offered again.
            m.installEnded()
            assertTrue(m.update.value is UpdateState.Available)
        }
    }

    @Test
    fun refusedOffersAreNoUpdate() = runBlocking {
        for ((case, build) in listOf("bad-signature" to 10L, "tampered" to 10L, "wrong-package" to 10L, "good" to 1L)) {
            StandIn().use { s ->
                s.offer(case, build)
                val m = model(s)
                withTimeout(10_000) { m.check().join() }
                assertEquals("$case $build", UpdateState.None, m.update.value)
            }
        }
    }

    @Test
    fun aFileThatIsNotTheSignedOneNeverReachesTheInstaller() = runBlocking {
        StandIn().use { s ->
            s.offer("bad-hash", 10)
            val m = model(s)
            m.check()
            withTimeout(10_000) { m.update.first { it is UpdateState.Available } }
            m.install()
            val failed = withTimeout(10_000) { m.update.first { it is UpdateState.Failed } } as UpdateState.Failed
            assertTrue(failed.reason, "SHA-256" in failed.reason)
            assertTrue(installed.isEmpty())
            assertFalse(File(tmp.root, "updates").listFiles().orEmpty().any())
        }
    }

    /** Hearth restarting (503) at the check: no update yet, and the next
     *  check (the app back in front, or the retry) offers it. */
    @Test
    fun hearthUnableToAnswerIsAskedAgain() = runBlocking {
        StandIn().use { s ->
            s.offer("unavailable", 10)
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val updater = Updater(core, s.releaseKey(), "com.danvics.hearth")
            val m = UpdateModel(updater, { installed += it }, File(tmp.root, "updates").path)
            withTimeout(10_000) { m.check().join() }
            assertEquals(UpdateState.None, m.update.value)
            assertEquals(15_000uL, updater.retryInMs())
            s.offer("good", 10)
            withTimeout(10_000) { m.check().join() }
            assertTrue(m.update.value is UpdateState.Available)
            assertNull(updater.retryInMs())
        }
    }

    /** An updater in memory: what it offers, and the core's wait after a
     *  check that got no answer. */
    private class FakeUpdater : UpdaterInterface {
        @Volatile var offered: Update? = null
        @Volatile var retry: ULong? = null
        @Volatile var checks = 0
        override suspend fun check(): Update? {
            checks++
            return offered
        }
        override suspend fun download(dir: String): String = error("not used")
        override suspend fun installLink(): String = error("not on Android")
        override fun retryInMs(): ULong? = retry
    }

    /** No answer: the model checks again by itself after the core's wait,
     *  without a new start or a return to the front; once answered, no
     *  more tries. */
    @Test
    fun noAnswerIsCheckedAgainByItself() = runBlocking {
        val fake = FakeUpdater().apply { retry = 50uL }
        val m = UpdateModel(fake, { installed += it }, File(tmp.root, "updates").path)
        withTimeout(10_000) { m.check().join() }
        assertEquals(UpdateState.None, m.update.value)
        fake.offered = Update("9.9.9", 10uL, 1uL)
        fake.retry = null
        withTimeout(10_000) { m.update.first { it is UpdateState.Available } }
        kotlinx.coroutines.delay(200)
        assertEquals(2, fake.checks)
    }

    @Test
    fun onlyTheDirectBuildHasTheUpdater() {
        assertFalse(Distribution.of("play").updater)
        assertTrue(Distribution.of("direct").updater)
        // Gradle refuses any other name; the app does too.
        assertThrows(IllegalStateException::class.java) { Distribution.of("store") }
        // The tests run on a direct build (ci/lanes/android.sh names it).
        assertEquals(Distribution.Direct, Distribution.current)
    }
}
