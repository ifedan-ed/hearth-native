// Hearth Talk for Android: chats and calls in an app of its own
// (docs/plans/native-everything.md, section 1), Jetpack Compose over the
// same core as Hearth (../shared builds and binds it), with Hearth's
// sign-in and one session for both apps (the system account).
//
// Settings (Gradle properties, -P):
//   hearth.abis  the device ABIs, comma-separated (as ../app)

import java.net.URI

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

// Hearth's address, written once in ../app/build.gradle.kts.
evaluationDependsOn(":app")
val hearthOrigin = project(":app").extra["hearthOrigin"] as String
// The version; talkBuild only goes up (an installed build must stay below).
val talkVersion = "0.2.12"
val talkBuild = 21

evaluationDependsOn(":shared")
val hostLibDir: File = project(":shared").extra["coreHostLibDir"] as File
val deviceAbis: List<String> = (providers.gradleProperty("hearth.abis").orNull ?: error("set -Phearth.abis (arm64-v8a, x86_64, or both)"))
    .split(",").map { it.trim() }.filter { it.isNotEmpty() }

android {
    namespace = "com.danvics.hearth.talk"
    compileSdk = 36
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "com.danvics.hearth.talk"
        minSdk = 29
        targetSdk = 36
        versionCode = talkBuild
        versionName = talkVersion
        buildConfigField("String", "HEARTH_ORIGIN", "\"$hearthOrigin\"")
        // Firebase's values for this app (hearth.push, read in ../app).
        @Suppress("UNCHECKED_CAST")
        (project(":app").extra["pushFields"] as (com.android.build.api.dsl.VariantDimension, List<String>) -> Unit)(
            this, (project(":app").extra["pushValues"] as (String) -> List<String>)("com.danvics.hearth.talk"),
        )
        buildConfigField("String", "HEARTH_PUBLIC_ORIGIN", "\"https://${project(":app").extra["hearthPublicHost"]}\"")
        // The hosts whose meeting links Talk opens (App Links, the manifest).
        manifestPlaceholders["hearthHost"] = URI(hearthOrigin).host
        manifestPlaceholders["hearthPublicHost"] = project(":app").extra["hearthPublicHost"] as String
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += deviceAbis }
    }

    buildTypes {
        release {
            // Built unsigned; ci/android-sign.sh signs it with Hearth's
            // release key (one key for both apps: they share the system
            // account, which only apps of one signature may read).
            isMinifyEnabled = true
            isShrinkResources = true
            // The core's keep rules come with the shared module, LiveKit's with its own.
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
        // The release build signed with the debug key, with the test
        // builds' seams: the speed budgets' build (as Hearth's).
        create("benchmark") {
            initWith(getByName("release"))
            isProfileable = true
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += "release"
        }
    }

    sourceSets {
        // The test builds (debug, benchmark): the sample chats (SampleTalk,
        // the mockups' people and photos from design/talk-samples) behind
        // the launch's `hearth.talk.samples` extra. The release build has
        // its own Samples (none).
        // With them, plain http to the stand-in for the UI tests' calls to
        // its test controls (src/samples' manifest and network config).
        for (b in listOf("debug", "benchmark")) {
            getByName(b).java.srcDir("src/samples/java")
            getByName(b).assets.srcDir("../../design/talk-samples")
            getByName(b).res.srcDir("src/samples/res")
            getByName(b).manifest.srcFile("src/samples/AndroidManifest.xml")
        }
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
        resources.excludes += listOf("META-INF/AL2.0", "META-INF/LGPL2.1")
    }

    testOptions {
        unitTests.all {
            // The chat's tests read links through the core (the host's
            // library, as Hearth's tests).
            it.systemProperty("jna.library.path", hostLibDir.path)
            it.dependsOn(":shared:coreHost")
            // The sample pictures, for the models' tests.
            it.systemProperty("talk.samples", rootDir.resolve("../design/talk-samples").path)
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

dependencies {
    // The core, sign-in, the session and Hearth's theme.
    implementation(project(":shared"))
    implementation(libs.livekit.android)
    // A web link in a message opens in a browser tab over Talk.
    implementation(libs.androidx.browser)

    testImplementation(libs.jna)
    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)

    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.core)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.uiautomator)
    debugImplementation(libs.compose.ui.test.manifest)
}
