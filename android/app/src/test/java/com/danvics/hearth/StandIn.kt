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

    /** What its releases offer next (core/crates/standin/src/releases.rs's
     *  cases: good, bad-signature, tampered, bad-hash, ...). */
    fun offer(case: String, build: Long) = post("/standin/release", """{"case":"$case","build":$build}""")

    /** Takes its network down ([up] false: every request but its own
     *  controls answers as if Hearth could not be reached) or back up. */
    fun network(up: Boolean) = post("/standin/network", """{"up":$up}""")

    /** A POST to one of its controls, which must succeed (most answer
     *  204; any 2xx is success). */
    fun post(path: String, body: String) {
        val c = java.net.URL("$origin$path").openConnection() as java.net.HttpURLConnection
        c.requestMethod = "POST"
        c.doOutput = true
        c.outputStream.use { it.write(body.toByteArray()) }
        check(c.responseCode in 200..299) { "$path: ${c.responseCode}" }
        c.disconnect()
    }

    /** Its network: [up] false answers every call as offline. */
    fun network(up: Boolean) = post("/standin/network", """{"up":$up}""")

    /** Its Library and files back as they started. */
    fun reset() = post("/standin/reset", "{}")

    private fun post(path: String, body: String) {
        val c = java.net.URL("$origin$path").openConnection() as java.net.HttpURLConnection
        c.requestMethod = "POST"
        c.doOutput = true
        c.setRequestProperty("Content-Type", "application/json")
        c.outputStream.use { it.write(body.toByteArray()) }
        check(c.responseCode == 204) { "$path: ${c.responseCode}" }
        c.disconnect()
    }

    /** The public half of its test release key. */
    fun releaseKey(): String {
        val text = java.net.URL("$origin/standin/release-key").readText()
        return Regex("\"key\":\"([^\"]+)\"").find(text)?.groupValues?.get(1) ?: error("no key in $text")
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
