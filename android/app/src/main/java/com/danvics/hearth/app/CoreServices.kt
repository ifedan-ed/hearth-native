package com.danvics.hearth.app

import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.platform.CoreEvents

/** The process's core, what it reports, and the Hearth it talks to. */
class CoreServices(
    val hearth: HearthInterface,
    val events: CoreEvents,
    val origin: String,
)
