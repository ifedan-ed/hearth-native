package com.danvics.hearth.files

import android.net.Uri

/**
 * What the UI tests hand the app in place of a system screen they cannot
 * drive reliably (the document picker, the photo picker, the scanner, the
 * camera). Set by a test, null otherwise:
 * the app then opens the real picker.
 */
object TestSeams {
    /** Files "picked" for an upload. */
    @Volatile var pickFiles: (() -> List<Uri>)? = null

    /** A scan "made" (the scanner is Google's own screen, which a test
     *  cannot drive): Scan's first pages and each Add pages. */
    @Volatile var scan: (() -> Scan)? = null

    /** Pictures "picked" for Quick capture (the photo picker is the
     *  system's own screen). */
    @Volatile var pickPictures: (() -> List<Uri>)? = null

    /** A photo "taken" into the file the camera would write (the camera is
     *  the system's own screen): true when one was written, as the
     *  camera's result says. The Copilot's and a note's Take photo. */
    @Volatile var takePhoto: ((java.io.File) -> Boolean)? = null
}
