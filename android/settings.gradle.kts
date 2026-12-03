// Hearth's Android apps: Hearth (app/) and Hearth Talk (talk/), over the
// library both use (shared/: the Rust core (../core), built with
// cargo-ndk and bound with UniFFI, sign-in, the session and the theme).
pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        // LiveKit's SDK (Hearth Talk's calls) names one library published
        // only on JitPack, its audio-device switcher; nothing else comes
        // from there.
        exclusiveContent {
            forRepository { maven("https://jitpack.io") }
            filter { includeGroup("com.github.davidliu") }
        }
    }
}
rootProject.name = "hearth-android"
include(":shared", ":app", ":talk")
