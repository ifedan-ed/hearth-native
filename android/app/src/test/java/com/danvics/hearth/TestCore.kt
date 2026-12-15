package com.danvics.hearth

import com.danvics.hearth.core.CoreConfig
import com.danvics.hearth.core.Hearth
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.platform.SealedSecretStore
import java.io.File

/** A core as the app makes it, over [origin], with its data in [dir], and
 *  the app in front (as HearthRoot tells it): the account's live
 *  connection opens once someone signs in. */
fun testCore(origin: String, dir: File, events: CoreEvents = CoreEvents()): Hearth =
    Hearth(
        CoreConfig(origin = origin, dataDir = File(dir, "core").path, platform = "android", build = 1u, version = "test", deviceName = "Test phone"),
        SealedSecretStore(File(dir, "secrets.bin"), PlainSealer()),
        events,
    ).also { it.liveFront(true) }
