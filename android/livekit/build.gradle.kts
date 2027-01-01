// LiveKit's Android SDK as Hearth Talk uses it: LiveKit's own 2.29.2 from
// Maven Central with one source file mended (offer.patch: LiveKit's change
// 1097). Without it a call's first offer could be made and never sent, and
// the phone then sent no sound, picture or whiteboard for the whole call.
//
// Only that file is compiled, with the Kotlin version and the settings
// LiveKit builds with, against LiveKit's own library. Its classes take the
// place of the old ones; the rest of the library stays as LiveKit
// published it, byte for byte. ci/lanes/android.sh (livekit_fork) runs
// publishLocal before the apps' builds: it puts the library in the local
// Maven repository at the version in ../gradle/libs.versions.toml, the
// only place the apps take it from (../settings.gradle.kts).
//
// TO DROP once a LiveKit release holds change 1097: this folder,
// livekit_fork, the repository's entry in ../settings.gradle.kts, and that
// release's number in ../gradle/libs.versions.toml.
import java.security.MessageDigest

plugins {
    kotlin("jvm") version "1.9.25"
}

val upstream = "2.29.2"
val version_ = providers.gradleProperty("hearth.livekit").get()

// What Maven Central must give, whoever serves it (SHA-256).
val sums = mapOf(
    "livekit-android-$upstream.aar" to "4ede9085f52df4f50f4218bfe523d9e808812db44c7443bba7fd3a7bc379f076",
    "livekit-android-$upstream-sources.jar" to "35bc336611ad4d1b7a9a760d29339c8edc86b028e8c9c6e6df2bda576cff127a",
    "livekit-android-$upstream.pom" to "44d72de421e3d62749e9e64339ff78a27b07ea8c59c68ba7f591cfe71b7d087c",
)

val livekit: Configuration by configurations.creating
val webrtc: Configuration by configurations.creating

dependencies {
    livekit("io.livekit:livekit-android:$upstream@aar")
    livekit("io.livekit:livekit-android:$upstream:sources@jar")
    livekit("io.livekit:livekit-android:$upstream@pom")
    // What the mended file is compiled against, at the versions LiveKit's
    // pom names. Nothing of it goes into the library.
    webrtc("io.github.webrtc-sdk:android-prefixed:150.7871.04@aar")
    // Android's own classes (SystemClock alone is used), as a library: no
    // Android SDK is needed here.
    compileOnly("com.google.android:android:4.1.1.4@jar")
    compileOnly("javax.sip:android-jain-sip-ri:1.3.0-91@jar")
    compileOnly("com.google.dagger:dagger:2.46@jar")
    compileOnly("javax.inject:javax.inject:1@jar")
    compileOnly("androidx.annotation:annotation-jvm:1.7.1@jar")
    compileOnly("org.jetbrains.kotlinx:kotlinx-coroutines-core-jvm:1.6.0@jar")
}

/** LiveKit's published file whose name ends in [end]. */
fun published(end: String) = livekit.files.single { it.name.endsWith(end) }

val work = layout.buildDirectory
// (Not "path": inside a task that is the task's own.)
val mendedClass = "io/livekit/android/room/PeerConnectionTransport"

// The published library opened, its sum checked first, and the one source
// file patched.
val unpack by tasks.registering {
    val patch = file("offer.patch")
    inputs.files(livekit, webrtc, patch)
    outputs.dirs(work.dir("livekit"), work.dir("webrtc"), work.dir("source"))
    doLast {
        check(livekit.files.size == sums.size) { "not LiveKit's three files: ${livekit.files}" }
        for (f in livekit.files) {
            val sum = MessageDigest.getInstance("SHA-256").digest(f.readBytes()).joinToString("") { "%02x".format(it) }
            check(sum == sums[f.name]) { "${f.name} is not the file this build pins: $sum" }
        }
        sync { from(zipTree(published(".aar"))); into(work.dir("livekit")) }
        sync { from(zipTree(webrtc.singleFile)); into(work.dir("webrtc")) }
        sync { from(zipTree(published("-sources.jar"))) { include("$mendedClass.kt") }; into(work.dir("source")) }
        // No fuzz, and forward only: a patch that does not fit exactly, or is
        // in already, stops the build (--batch would take it out again and
        // say that all went well).
        // Started once, by hand, so that what it says is in the log.
        val run = ProcessBuilder("patch", "-p1", "--fuzz=0", "--forward", "-d", work.dir("source").get().asFile.path, "-i", patch.path)
            .redirectErrorStream(true).start()
        val said = run.inputStream.bufferedReader().readText()
        check(run.waitFor() == 0) { "offer.patch does not fit:\n$said" }
    }
}

val classes = files(work.file("livekit/classes.jar")).builtBy(unpack)

kotlin {
    sourceSets.main { kotlin.setSrcDirs(listOf(work.dir("source"))) }
}
java {
    sourceCompatibility = JavaVersion.VERSION_1_8
    targetCompatibility = JavaVersion.VERSION_1_8
}
dependencies {
    compileOnly(classes)
    // (That library's own classes.jar is empty: all is in this one.)
    compileOnly(files(work.file("webrtc/libs/shadow-all.jar")).builtBy(unpack))
}
tasks.compileKotlin {
    dependsOn(unpack)
    // The file uses what is internal to LiveKit's module, and its own
    // internal names carry the module's.
    friendPaths.from(classes)
    compilerOptions {
        moduleName.set("livekit-android-sdk_release")
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_1_8)
        freeCompilerArgs.addAll("-Xinline-classes", "-opt-in=kotlin.RequiresOptIn", "-opt-in=io.livekit.android.annotations.Beta")
    }
}

// LiveKit's classes with the mended file's in place of the old ones. The
// two Dagger generated from it (_Factory) stay: its constructor is as it was.
val mended by tasks.registering(Jar::class) {
    destinationDirectory.set(work.dir("mended"))
    archiveFileName.set("classes.jar")
    isPreserveFileTimestamps = false
    // An old class left beside its mended one stops the build.
    duplicatesStrategy = DuplicatesStrategy.FAIL
    isReproducibleFileOrder = true
    from(zipTree(classes.singleFile).matching { exclude("$mendedClass.class", "$mendedClass\$*.class", "${mendedClass}Kt.class", "${mendedClass}Kt\$*.class") })
    from(tasks.compileKotlin.flatMap { it.destinationDirectory }) { include("$mendedClass*.class") }
    dependsOn(unpack)
}

val aar by tasks.registering(Zip::class) {
    destinationDirectory.set(work.dir("mended"))
    archiveFileName.set("livekit-android-$version_.aar")
    isPreserveFileTimestamps = false
    isReproducibleFileOrder = true
    from(work.dir("livekit")) { exclude("classes.jar") }
    from(mended)
    // Apache-2.0: the licence, and what was changed, with the library.
    from(listOf("LICENSE", "offer.patch")) { into("META-INF/hearth") }
    dependsOn(unpack)
}

tasks.register<Copy>("publishLocal") {
    from(aar)
    // LiveKit's own pom at this version. The mark that sends Gradle to the
    // module file goes: that file names the library it came with.
    from(provider { published(".pom") }) {
        rename { "livekit-android-$version_.pom" }
        filter { line: String ->
            if (line == "  <version>$upstream</version>") "  <version>$version_</version>"
            else line.replace("do_not_remove: published-with-gradle-metadata", "no module file here")
        }
    }
    into(file("${System.getProperty("user.home")}/.m2/repository/io/livekit/livekit-android/$version_"))
}
