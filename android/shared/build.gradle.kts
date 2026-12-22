// The library Hearth and Hearth Talk share (android/app, android/talk):
// hearth-core (../../core) and its bindings, sign-in and the Server field,
// the session, the secret store and Hearth's theme. Moved here from the
// Hearth app so both apps use one copy (docs/plans/native-everything.md,
// section 0: one sign-in for both).
//
// The core is built here, not committed: cargo-ndk compiles it for the
// device's ABIs into build/core/jniLibs, the host's own build of it gives
// the JVM tests a library to load, and UniFFI writes the Kotlin bindings
// (package com.danvics.hearth.core) from that build into build/core/kotlin.
// cargo decides itself what is out of date, so its tasks always run. Both
// apps get the library and the bindings through this module.
//
// Settings (Gradle properties, -P):
//   hearth.abis  the device ABIs to build the core for, comma-separated
//                (the emulator lane: x86_64; the release: arm64-v8a)
//   hearth.speedLane  on or off: the core's speed-lane feature, the live
//                speed lane's test switch (set_downloads_one_stream_for_test,
//                which LiveTransferSpeed calls). on for the lane's test
//                builds, off for releases, so no shipped app has it.
//                coreSwitchCheck holds every build to it (below).
import java.io.ByteArrayOutputStream
import javax.inject.Inject

plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

val deviceAbis: List<String> = (providers.gradleProperty("hearth.abis").orNull ?: error("set -Phearth.abis (arm64-v8a, x86_64, or both)"))
    .split(",").map { it.trim() }.filter { it.isNotEmpty() }
val speedLane: Boolean = when (val v = providers.gradleProperty("hearth.speedLane").orNull) {
    "on" -> true
    "off" -> false
    else -> error("set -Phearth.speedLane=on (the lane's test builds) or off (releases), not ${v ?: "nothing"}")
}
// cargo's arguments for the core's features: the speed lane's switch or none.
val coreFeatures: List<String> = if (speedLane) listOf("--features", "speed-lane") else emptyList()
val coreDir: File = rootDir.resolve("../core").canonicalFile
// Cargo's target folder: CARGO_TARGET_DIR when set (the test machine's job keeps
// one per slot), else the core's own.
val cargoTarget: File = System.getenv("CARGO_TARGET_DIR")?.let(::File) ?: coreDir.resolve("target")
val hostLibDir: File = cargoTarget.resolve("debug")

/** Runs cargo in the core's workspace. */
abstract class CargoTask : DefaultTask() {
    @get:Inject abstract val exec: ExecOperations
    @get:Internal abstract val workspace: DirectoryProperty

    init {
        // cargo's own fingerprints decide what to rebuild.
        outputs.upToDateWhen { false }
    }

    protected fun cargo(vararg args: String) {
        exec.exec {
            workingDir = workspace.get().asFile
            commandLine(listOf("cargo") + args)
        }
    }
}

/** The core for the device's ABIs (release: the speed budgets and the
 *  size budget hold for what ships), into outDir/<abi>/libhearth_core.so. */
abstract class CoreAndroidLibs : CargoTask() {
    @get:Input abstract val abis: ListProperty<String>
    @get:Input abstract val features: ListProperty<String>
    @get:OutputDirectory abstract val outDir: DirectoryProperty

    @TaskAction
    fun build() {
        val out = outDir.get().asFile
        out.deleteRecursively()
        out.mkdirs()
        val targets = abis.get().flatMap { listOf("-t", it) }.toTypedArray()
        cargo(
            "ndk", *targets, "--platform", "29", "-o", out.path, "build", "-p", "hearth-core-ffi", "--release", "--locked",
            *features.get().toTypedArray(),
        )
    }
}

/** The host's debug build of the core and the stand-in Hearth: the
 *  library the bindings are read from and the JVM tests load. */
abstract class CoreHost : CargoTask() {
    @get:Input abstract val features: ListProperty<String>

    @TaskAction
    fun build() {
        // The device's features too: the bindings are read from this build.
        cargo("build", "-p", "hearth-core-ffi", "-p", "hearth-core-standin", "--locked", *features.get().toTypedArray())
    }
}

/** UniFFI's Kotlin bindings, read from the host library's metadata. */
abstract class CoreKotlinBindings : CargoTask() {
    @get:Internal abstract val library: RegularFileProperty
    @get:OutputDirectory abstract val outDir: DirectoryProperty

    @TaskAction
    fun generate() {
        val out = outDir.get().asFile
        out.deleteRecursively()
        cargo(
            "run", "-q", "-p", "hearth-core-ffi", "--features", "bindgen", "--bin", "uniffi-bindgen", "--locked", "--",
            "generate", "--library", library.get().asFile.path, "--language", "kotlin", "--no-format", "--out-dir", out.path,
        )
    }
}

val coreHost = tasks.register<CoreHost>("coreHost") {
    workspace.set(coreDir)
    features.set(coreFeatures)
}
val coreAndroidLibs = tasks.register<CoreAndroidLibs>("coreAndroidLibs") {
    workspace.set(coreDir)
    abis.set(deviceAbis)
    features.set(coreFeatures)
    outDir.set(layout.buildDirectory.dir("core/jniLibs"))
}
val coreKotlinBindings = tasks.register<CoreKotlinBindings>("coreKotlinBindings") {
    dependsOn(coreHost)
    workspace.set(coreDir)
    library.set(hostLibDir.resolve("libhearth_core.so"))
    outDir.set(layout.buildDirectory.dir("core/kotlin"))
}


/** Fails the build unless the speed lane's switch is in it exactly when
 *  hearth.speedLane is on: off (every release), neither the device
 *  libraries' exported symbols nor the Kotlin bindings may carry it; on
 *  (the lane), both must, or LiveTransferSpeed would time nothing. Read
 *  from what was built, not from the setting, so a feature that leaks in
 *  or drops out some other way fails too. No way to skip it: a release
 *  that can turn ranged downloads off is the thing it stops. */
abstract class CoreSwitchCheck : DefaultTask() {
    @get:Inject abstract val exec: ExecOperations
    @get:Input abstract val wanted: Property<Boolean>
    @get:Input abstract val abis: ListProperty<String>
    @get:Internal abstract val libs: DirectoryProperty
    @get:Internal abstract val bindings: DirectoryProperty

    init {
        // Its inputs are rebuilt every time (cargo's tasks always run).
        outputs.upToDateWhen { false }
    }

    @TaskAction
    fun check() {
        val symbol = "set_downloads_one_stream_for_test"
        val binding = "setDownloadsOneStreamForTest"
        // The NDK's llvm-nm reads every ABI's ELF; cargo-ndk needs the NDK
        // here anyway.
        val ndk = System.getenv("ANDROID_NDK_HOME") ?: error("coreSwitchCheck: set ANDROID_NDK_HOME (cargo-ndk's NDK)")
        val nm = File(ndk, "toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-nm")
        val wrong = mutableListOf<String>()
        for (abi in abis.get()) {
            val so = libs.get().asFile.resolve("$abi/libhearth_core.so")
            check(so.isFile) { "coreSwitchCheck: no core library for $abi at $so" }
            val out = ByteArrayOutputStream()
            exec.exec {
                commandLine(nm.path, "-D", "--defined-only", so.path)
                standardOutput = out
            }
            if (out.toString().contains(symbol) != wanted.get()) wrong += "$abi/libhearth_core.so"
        }
        val kotlin = bindings.get().asFile.walk().filter { it.extension == "kt" }.toList()
        check(kotlin.isNotEmpty()) { "coreSwitchCheck: no Kotlin bindings in ${bindings.get().asFile}" }
        if (kotlin.any { it.readText().contains(binding) } != wanted.get()) wrong += "the Kotlin bindings"
        if (wrong.isNotEmpty()) {
            val state = if (wanted.get()) "on" else "off"
            val what = if (wanted.get()) "$symbol missing from" else "$symbol found in"
            throw GradleException("hearth.speedLane=$state build: $what ${wrong.joinToString(", ")}")
        }
    }
}

val coreSwitchCheck = tasks.register<CoreSwitchCheck>("coreSwitchCheck") {
    dependsOn(coreAndroidLibs, coreKotlinBindings)
    wanted.set(speedLane)
    abis.set(deviceAbis)
    libs.set(coreAndroidLibs.flatMap { it.outDir })
    bindings.set(coreKotlinBindings.flatMap { it.outDir })
}
// Every build of this module, and so of both apps, passes it first.
tasks.matching { it.name == "preBuild" }.configureEach { dependsOn(coreSwitchCheck) }

// The host's library folder, for the apps' JVM tests (jna.library.path and
// the stand-in beside it).
extra["coreHostLibDir"] = hostLibDir

android {
    namespace = "com.danvics.hearth.shared"
    compileSdk = 36
    buildToolsVersion = "36.0.0"

    defaultConfig {
        minSdk = 29
        ndk { abiFilters += deviceAbis }
        // The bindings and JNA stay whole in every app that shrinks.
        consumerProguardFiles("consumer-rules.pro")
    }

    buildFeatures {
        compose = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    lint {
        abortOnError = true
        checkReleaseBuilds = false
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

androidComponents {
    onVariants { variant ->
        variant.sources.java?.addGeneratedSourceDirectory(coreKotlinBindings, CoreKotlinBindings::outDir)
        variant.sources.jniLibs?.addGeneratedSourceDirectory(coreAndroidLibs, CoreAndroidLibs::outDir)
    }
}

dependencies {
    api(libs.androidx.core.ktx)
    api(libs.androidx.activity.compose)
    api(libs.androidx.lifecycle.runtime.compose)
    api(libs.androidx.lifecycle.viewmodel.compose)
    api(libs.androidx.credentials)
    api(libs.androidx.credentials.play)
    // The server's own sign-in page, in a browser tab (signin/WebSignIn.kt).
    implementation(libs.androidx.browser)
    api(libs.kotlinx.coroutines.android)
    api(libs.firebase.messaging)
    api(platform(libs.compose.bom))
    api(libs.compose.ui)
    api(libs.compose.ui.tooling.preview)
    api(libs.compose.material3)
    // The UniFFI bindings call the core through JNA; the AAR carries its
    // native part for each ABI.
    api(libs.jna) { artifact { type = "aar" } }
}
