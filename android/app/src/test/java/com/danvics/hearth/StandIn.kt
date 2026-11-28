package com.danvics.hearth

import java.io.File
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket

/**
 * The stand-in Hearth (core/crates/standin) for the JVM tests: the host
 * build the Gradle test task names in `hearth.standin`, on a free port.
 * Its state (who is signed in, the grant's polls) lives as long as it does.
 */
class StandIn : AutoCloseable {
    private val port = ServerSocket(0).use { it.localPort }
    private val process: Process

    /** Its address, for CoreConfig.origin. */
    val origin = "http://127.0.0.1:$port"

    init {
        val bin = System.getProperty("hearth.standin") ?: error("hearth.standin is not set (run through Gradle)")
        check(File(bin).canExecute()) { "no stand-in at $bin" }
        process = ProcessBuilder(bin, "--listen", "127.0.0.1:$port").redirectErrorStream(true).redirectOutput(ProcessBuilder.Redirect.appendTo(File("/dev/null"))).start()
        val until = System.currentTimeMillis() + 10_000
        while (!listening()) {
            check(process.isAlive) { "the stand-in stopped" }
            check(System.currentTimeMillis() < until) { "the stand-in did not start" }
            Thread.sleep(20)
        }
    }

    private fun listening() = try {
        Socket().use { it.connect(InetSocketAddress("127.0.0.1", port), 200) }
        true
    } catch (e: java.io.IOException) {
        false
    }

    override fun close() {
        process.destroy()
        process.waitFor()
    }
}
