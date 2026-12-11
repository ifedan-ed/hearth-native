// The Hearth app: Jetpack Compose over hearth-core (../../core), which
// the shared module (../shared) builds and binds, with the sign-in, the
// session and the theme Hearth Talk (../talk) uses too.
//
// Settings (Gradle properties, -P):
//   hearth.abis  the device ABIs, comma-separated (read by ../shared too;
//                the emulator lane: x86_64; the release: arm64-v8a)
//   hearth.distribution  where this build is installed from, required on
//                every call with no default (docs/decisions.md, "In-app
//                updates"): `direct` (the APK on Get the apps, adb, and
//                every debug, benchmark and test build) has the in-app
//                updater and REQUEST_INSTALL_PACKAGES; `play` (the AAB
//                for Google Play, which updates it) has neither
import java.net.URI

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

// Hearth's address, built in and written once (AGENTS.md): no screen asks
// for another. The public mirror's filter writes hearth.example here.
// Hearth Talk (../talk) reads it from here (extra["hearthOrigin"]).
val hearthOrigin = "https://hearth.example"
extra["hearthOrigin"] = hearthOrigin
// A second Hearth whose passkeys and links the apps are associated with:
// the public one (docs/decisions.md, "The built-in address moves with
// Hearth"). Only a name for those two associations: no default server,
// no data folder of its own kind.
val hearthPublicHost = "hearthsuite.cloud"
extra["hearthPublicHost"] = hearthPublicHost
// The version. versionCode stays above the Expo builds' (their last
// Android build was 1, appVersionSource remote) so this APK installs over
// them under the same key (D8).
val hearthVersion = "1.6.1"
// The public half of Hearth's release key (Ed25519, base64 of the raw 32
// bytes), built in and written once like the address: the in-app updater
// takes a build only when Hearth's manifest of it is signed by this key
// (docs/decisions.md, "In-app updates"). The private half stays on Hearth.
val hearthReleaseKey = "2tLc6jpqGAjwIy8IhxHVckK2M9/tKySN3Zc1o1xEPQI=" // gitleaks:allow (a public key)
val hearthBuild = 28

// The core, its bindings and the host library come from the shared module.
evaluationDependsOn(":shared")
val hostLibDir: File = project(":shared").extra["coreHostLibDir"] as File
val deviceAbis: List<String> = (providers.gradleProperty("hearth.abis").orNull ?: error("set -Phearth.abis (arm64-v8a, x86_64, or both)"))
    .split(",").map { it.trim() }.filter { it.isNotEmpty() }
// Where the build goes, named on every call: Play's build drops the
// updater and its permission at build time (src/play/AndroidManifest.xml
// and BuildConfig.HEARTH_DISTRIBUTION, read by updates/Distribution).
val distributions = setOf("direct", "play")
val distribution: String = (providers.gradleProperty("hearth.distribution").orNull ?: error("set -Phearth.distribution (direct or play)"))
    .also { require(it in distributions) { "hearth.distribution is direct or play, not \"$it\"" } }

// Push, named on every call: `off` (the lanes' test builds: no Firebase
// project is asked for anything), or the path of Firebase's
// google-services.json (absolute, or from android/), which is never
// committed (it lists the owner's
// other apps): each app takes its own four values from it into
// BuildConfig, and platform/Push.kt sets Firebase up from them.
val pushFile: String = providers.gradleProperty("hearth.push").orNull ?: error("set -Phearth.push (off, or the path of google-services.json)")

/** Firebase's values for the app [pkg]: its app id, the API key, the
 *  project's id and its sender number; four empty strings when push is off. */
val pushValues: (String) -> List<String> = { pkg ->
    if (pushFile == "off") {
        listOf("", "", "", "")
    } else {
        val json = groovy.json.JsonSlurper().parse(rootProject.file(pushFile)) as Map<*, *>
        val project = json["project_info"] as Map<*, *>
        val client = (json["client"] as List<*>).map { it as Map<*, *> }.firstOrNull {
            ((it["client_info"] as Map<*, *>)["android_client_info"] as Map<*, *>)["package_name"] == pkg
        } ?: error("$pushFile has no app $pkg")
        listOf(
            (client["client_info"] as Map<*, *>)["mobilesdk_app_id"] as String,
            ((client["api_key"] as List<*>).first() as Map<*, *>)["current_key"] as String,
            project["project_id"] as String,
            project["project_number"] as String,
        )
    }
}
// Hearth Talk (../talk) takes its own values through this.
extra["pushValues"] = pushValues

/** [values] as the four BuildConfig fields Push.Settings reads. */
val pushFields: (com.android.build.api.dsl.VariantDimension, List<String>) -> Unit = { config, values ->
    listOf("PUSH_APP_ID", "PUSH_API_KEY", "PUSH_PROJECT_ID", "PUSH_SENDER_ID").zip(values).forEach { (name, value) ->
        config.buildConfigField("String", name, "\"$value\"")
    }
}
extra["pushFields"] = pushFields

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
        buildConfigField("String", "HEARTH_PUBLIC_ORIGIN", "\"https://$hearthPublicHost\"")
        buildConfigField("String", "HEARTH_RELEASE_KEY", "\"$hearthReleaseKey\"")
        buildConfigField("String", "HEARTH_DISTRIBUTION", "\"$distribution\"")
        pushFields(this, pushValues("com.danvics.hearth"))
        // The App Links' host, from the same one place.
        manifestPlaceholders["hearthHost"] = URI(hearthOrigin).host
        manifestPlaceholders["hearthPublicHost"] = hearthPublicHost
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += deviceAbis }
    }

    buildTypes {
        release {
            // Built unsigned; ci/android-sign.sh signs it with the release
            // key on the build server only.
            isMinifyEnabled = true
            isShrinkResources = true
            // The core's keep rules come with the shared module (consumer-rules.pro).
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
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
        // Play's release: the updater's permission and receiver removed
        // from the merged manifest (Play updates the app).
        if (distribution == "play") getByName("release").manifest.srcFile("src/play/AndroidManifest.xml")
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
        // Readium's libraries are built with it and require it of the app.
        isCoreLibraryDesugaringEnabled = true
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
            it.dependsOn(":shared:coreHost")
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
    // The core and its bindings, sign-in, the session, the theme; with
    // them Compose, Material 3, coroutines and Credential Manager.
    implementation(project(":shared"))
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
    implementation(libs.androidx.graphics.core)
    implementation(libs.androidx.input.motionprediction)
    // The Library's reader: Readium renders EPUBs in its navigator
    // fragment (hosted by reader/ReaderActivity), from the device's copy.
    implementation(libs.readium.shared)
    implementation(libs.readium.streamer)
    implementation(libs.readium.navigator)
    implementation(libs.androidx.fragment.ktx)
    coreLibraryDesugaring(libs.desugar.jdk.libs)
    // Read aloud's media session, notification and lock screen controls.
    implementation(libs.media3.session)
    implementation(libs.media3.common.ktx)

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
    // The text field's own menu (the system's floating bar, outside
    // Compose's tree): NotesPasteTest taps Paste as plain text in it.
    androidTestImplementation(libs.androidx.test.uiautomator)
    debugImplementation(libs.compose.ui.test.manifest)
}
