package com.danvics.hearth

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExecutorCoroutineDispatcher
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.junit.rules.TestWatcher
import org.junit.runner.Description
import java.util.concurrent.Executors

/**
 * Dispatchers.Main for the models' viewModelScope on the JVM: one thread
 * of its own, as Android's main thread is, so the models run as in the
 * app while the core works on its threads.
 */
class MainRule : TestWatcher() {
    private lateinit var main: ExecutorCoroutineDispatcher

    override fun starting(description: Description) {
        main = Executors.newSingleThreadExecutor { Thread(it, "main") }.asCoroutineDispatcher()
        Dispatchers.setMain(main)
    }

    override fun finished(description: Description) {
        Dispatchers.resetMain()
        main.close()
    }
}
