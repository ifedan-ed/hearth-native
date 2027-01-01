package com.danvics.hearth

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.test.setMain
import org.junit.rules.TestWatcher
import org.junit.runner.Description
import java.util.concurrent.Executors

/**
 * Dispatchers.Main for the models' viewModelScope on the JVM: one thread
 * of its own, as Android's main thread is, so the models run as in the
 * app while the core works on its threads.
 *
 * It stays after the test, as in the app: a model's work on the core's
 * threads may come back just after the test's end, and with no Main there
 * its error failed whichever test ran next (PageWorkTest, 27 December
 * 2026). The next test's rule puts its own in its place.
 */
class MainRule : TestWatcher() {
    override fun starting(description: Description) {
        val main = Executors.newSingleThreadExecutor { Thread(it, "main").apply { isDaemon = true } }
        Dispatchers.setMain(main.asCoroutineDispatcher())
    }
}
