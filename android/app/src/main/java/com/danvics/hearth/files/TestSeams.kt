package com.danvics.hearth.files

import android.net.Uri

/**
 * What the UI tests hand the app in place of a system screen they cannot
 * drive reliably (the document picker). Set by a test, null otherwise:
 * the app then opens the real picker.
 */
object TestSeams {
    /** Files "picked" for an upload. */
    @Volatile var pickFiles: (() -> List<Uri>)? = null

    /** A scan "made" (the scanner is Google's own screen, which a test
     *  cannot drive). */
    @Volatile var scan: (() -> Scan)? = null
}
