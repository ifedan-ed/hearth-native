package com.danvics.hearth.app

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Runs one of the core's calls on the IO threads. The core says a call is
 * done from a thread of its own, inside a callback; a caller whose
 * dispatcher resumes in place (the Compose test harness's does) would go
 * on inside that callback, and its next poll of the core would call back
 * again within it, which the JVM bridge does not allow (the process
 * aborts: "attempting to detach while still running code"). The IO
 * dispatcher always moves the rest back to its own threads.
 */
suspend fun <T> coreCall(call: suspend () -> T): T = withContext(Dispatchers.IO) { call() }
