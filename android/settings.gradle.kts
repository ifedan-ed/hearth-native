// Hearth's Android apps: Hearth (app/) and Hearth Talk (talk/), over the
// library both use (shared/: the Rust core (../core), built with
// cargo-ndk and bound with UniFFI, sign-in, the session and the theme).
// Maven Central's content is read first from Google's copy of it, then
// from Maven Central itself: Central rate-limits GitHub's runners (429,
// three builds stopped on 2026-12-05, the release among them), and the
// copy serves the same files from Google's storage. Both hold the same
// artifacts, so which one answers changes nothing that is built.
val mavenCentralCopy = "https://maven-central.storage-download.googleapis.com/maven2/"

pluginManagement {
    repositories {
        google()
        // mavenCentralCopy's address: this block is read before the rest
        // of the file, so it cannot use the value above.
        maven("https://maven-central.storage-download.googleapis.com/maven2/")
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        maven(mavenCentralCopy)
        mavenCentral()
        // LiveKit's SDK (Hearth Talk's calls) names one library published
        // only on JitPack, its audio-device switcher; nothing else comes
        // from there.
        exclusiveContent {
            forRepository { maven("https://jitpack.io") }
            filter { includeGroup("com.github.davidliu") }
        }
        // Readium only from the local Maven repository (and the local
        // Maven repository only for Readium): Hearth's own
        // build of it (ci/lanes/android.sh, readium_fork), never
        // upstream's from Maven Central.
        exclusiveContent {
            forRepository { mavenLocal() }
            filter { includeGroup("org.readium.kotlin-toolkit") }
        }
        // LiveKit's SDK with its offer mended (livekit/build.gradle.kts;
        // ci/lanes/android.sh, livekit_fork), in the same way. What it is
        // built on comes from Maven Central as before.
        exclusiveContent {
            forRepository { mavenLocal() }
            filter { includeModule("io.livekit", "livekit-android") }
        }
    }
}
rootProject.name = "hearth-android"
include(":shared", ":app", ":talk")
