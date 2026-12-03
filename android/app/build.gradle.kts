// The Android app: Jetpack Compose over hearth-core (../../core).
//
// The core is built here, not committed: cargo-ndk compiles it for the
// device's ABIs into build/core/jniLibs, the host's own build of it gives
// the JVM tests a library to load, and UniFFI writes the Kotlin bindings
// (package com.danvics.hearth.core) from that build into build/core/kotlin.
// cargo decides itself what is out of date, so its tasks always run.
//
// Settings (Gradle properties, -P):
//   hearth.abis  the device ABIs to build the core for, comma-separated
//                (the emulator lane: x86_64; the release: arm64-v8a)
import java.net.URI
import javax.inject.Inject

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

// Hearth's address, built in and written once (AGENTS.md): no screen asks
// for another. The public mirror's filter writes hearth.example here.
val hearthOrigin = "https://hearth.example"
// The version. versionCode stays above the Expo builds' (their last
// Android build was 1, appVersionSource remote) so this APK installs over
// them under the same key (D8).
val hearthVersion = "1.5.1"
// The public half of Hearth's release key (Ed25519, base64 of the raw 32
// bytes), built in and written once like the address: the in-app updater
// takes a build only when Hearth's manifest of it is signed by this key
// (docs/decisions.md, "In-app updates"). The private half stays on Hearth.
val hearthReleaseKey = "2tLc6jpqGAjwIy8IhxHVckK2M9/tKySN3Zc1o1xEPQI=" // gitleaks:allow (a public key)
val hearthBuild = 14

val deviceAbis: List<String> = (providers.gradleProperty("hearth.abis").orNull ?: error("set -Phearth.abis (arm64-v8a, x86_64, or both)"))
    .split(",").map { it.trim() }.filter { it.isNotEmpty() }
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
    @get:OutputDirectory abstract val outDir: DirectoryProperty

    @TaskAction
    fun build() {
        val out = outDir.get().asFile
        out.deleteRecursively()
        out.mkdirs()
        val targets = abis.get().flatMap { listOf("-t", it) }.toTypedArray()
        cargo("ndk", *targets, "--platform", "29", "-o", out.path, "build", "-p", "hearth-core-ffi", "--release", "--locked")
    }
}

/** The host's debug build of the core and the stand-in Hearth: the
 *  library the bindings are read from and the JVM tests load. */
abstract class CoreHost : CargoTask() {
    @TaskAction
    fun build() {
        cargo("build", "-p", "hearth-core-ffi", "-p", "hearth-core-standin", "--locked")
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
}
val coreAndroidLibs = tasks.register<CoreAndroidLibs>("coreAndroidLibs") {
    workspace.set(coreDir)
    abis.set(deviceAbis)
    outDir.set(layout.buildDirectory.dir("core/jniLibs"))
}
val coreKotlinBindings = tasks.register<CoreKotlinBindings>("coreKotlinBindings") {
    dependsOn(coreHost)
    workspace.set(coreDir)
    library.set(hostLibDir.resolve("libhearth_core.so"))
    outDir.set(layout.buildDirectory.dir("core/kotlin"))
}

android {
    namespace = "com.danvics.hearth"
    compileSdk = 36
    // The native image's build tools (ci/images/native.Dockerfile); the
    // plugin's own default (35.0.0) is not in the image.
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "com.danvics.hearth"
        minSdk = 29
        targetSdk = 36
        versionCode = hearthBuild
        versionName = hearthVersion
        buildConfigField("String", "HEARTH_ORIGIN", "\"$hearthOrigin\"")
        buildConfigField("String", "HEARTH_RELEASE_KEY", "\"$hearthReleaseKey\"")
        // The App Links' host, from the same one place.
        manifestPlaceholders["hearthHost"] = URI(hearthOrigin).host
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += deviceAbis }
    }

    buildTypes {
        release {
            // Built unsigned; ci/android-sign.sh signs it with the release
            // key on the build server only.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
        // The release build (R8 and its rules, debuggable off) signed with
        // the debug key and taking the stand-in's address like a debug
        // build: the build the speed budgets are measured on, and the
        // emulator's proof that R8 keeps what the core's bindings need.
        create("benchmark") {
            initWith(getByName("release"))
            isProfileable = true
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += "release"
        }
    }

    sourceSets {
        // The test builds take Hearth's address from the launch intent
        // (LaunchOrigin); the release build's LaunchOrigin has only the
        // built-in one.
        getByName("debug").java.srcDir("src/testOrigin/java")
        getByName("benchmark").java.srcDir("src/testOrigin/java")
        // ...and have the cold start's floor activity (FloorActivity).
        getByName("debug").manifest.srcFile("src/testOrigin/AndroidManifest.xml")
        getByName("benchmark").manifest.srcFile("src/testOrigin/AndroidManifest.xml")
        getByName("debug").res.srcDir("src/testOrigin/res")
        getByName("benchmark").res.srcDir("src/testOrigin/res")
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        // JNA's own desktop libraries are not for the device.
        resources.excludes += listOf("META-INF/AL2.0", "META-INF/LGPL2.1")
    }

    testOptions {
        unitTests.all {
            // The JVM tests load the host's build of the core and start
            // the stand-in Hearth from the same build.
            it.systemProperty("jna.library.path", hostLibDir.path)
            it.systemProperty("hearth.standin", hostLibDir.resolve("hearth-standin").path)
            it.dependsOn(coreHost)
        }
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
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.credentials)
    implementation(libs.androidx.credentials.play)
    implementation(libs.androidx.browser)
    // The web screens' pull to refresh around the web view.
    implementation(libs.androidx.swiperefreshlayout)
    // Scan: Google's document scanner (edges, crop, perspective, filters,
    // several pages; on the device, through Play services, no camera
    // permission of the app's own).
    implementation(libs.mlkit.document.scanner)
    implementation(libs.androidx.work)
    // Notes' drawings: the stroke under the pen in the front buffer, and
    // the motion predictor ahead of it.
    implementation(libs.androidx.ink.authoring)
    implementation(libs.androidx.ink.brush)
    implementation(libs.androidx.ink.strokes)
    implementation(libs.androidx.input.motionprediction)
    implementation(libs.kotlinx.coroutines.android)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.ui.tooling.preview)
    implementation(libs.compose.material3)
    // The UniFFI bindings call the core through JNA; the AAR carries its
    // native part for each ABI.
    implementation(libs.jna) { artifact { type = "aar" } }

    // The JVM tests: JNA's jar (its native part for the host).
    testImplementation(libs.jna)
    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)

    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.core)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.work.testing)
    debugImplementation(libs.compose.ui.test.manifest)
}
