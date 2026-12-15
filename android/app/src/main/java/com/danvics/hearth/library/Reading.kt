package com.danvics.hearth.library

import androidx.compose.runtime.staticCompositionLocalOf
import com.danvics.hearth.core.FileEntry

/**
 * Read, for a PDF: the action the web's PDF screen has. The PDF joins the
 * Library (Hearth's reader opens it once) and is there next time. Offered
 * in a PDF's file menu ([read]: it joins and opens) and in the PDF
 * screen's own menu ([add]: it is open already), where [held] shows it as
 * done. The shell provides it when the account has the Library; null
 * otherwise, and neither menu shows the action. A book needs none:
 * opening it is reading it.
 */
class Reading(
    /** Whether the Library holds the file with this id (as last listed). */
    val held: (Long) -> Boolean,
    /** Puts the PDF in the Library and opens it. */
    val read: (FileEntry) -> Unit,
    /** Puts the PDF in the Library (it is on the screen already). */
    val add: (FileEntry) -> Unit,
)

/** The signed-in shell's [Reading], for the screens' menus. */
val LocalReading = staticCompositionLocalOf<Reading?> { null }
