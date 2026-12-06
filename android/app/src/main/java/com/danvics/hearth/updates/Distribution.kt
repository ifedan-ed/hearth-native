package com.danvics.hearth.updates

import com.danvics.hearth.BuildConfig

/**
 * Where this build is installed from, chosen when it is built (Gradle's
 * required hearth.distribution, written into BuildConfig;
 * docs/decisions.md, "In-app updates"). The one rule for the in-app
 * updater: the APK on Hearth's Get the apps page (and every test build)
 * updates itself from Hearth; Google Play's build is Play's to update
 * (its policy, its key), so it has no updater and its manifest has no
 * REQUEST_INSTALL_PACKAGES (src/play/AndroidManifest.xml).
 */
enum class Distribution(val updater: Boolean) {
    Direct(updater = true),
    Play(updater = false);

    companion object {
        /** This build's distribution. */
        val current: Distribution get() = of(BuildConfig.HEARTH_DISTRIBUTION)

        /** The distribution Gradle names [name]; any other name is a build error. */
        fun of(name: String): Distribution = when (name) {
            "direct" -> Direct
            "play" -> Play
            else -> error("unknown distribution \"$name\"")
        }
    }
}
