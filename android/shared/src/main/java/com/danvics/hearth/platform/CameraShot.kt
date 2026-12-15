package com.danvics.hearth.platform

import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import java.io.File

/**
 * The file the camera is writing a photo into, from the moment it is
 * launched until its result comes back. Android may destroy the activity
 * (and often the whole process) behind the camera; the result is then
 * delivered to a new composition, so the file is kept in the saved
 * instance state. Held in plain `remember` it came back as null, and the
 * photo just taken was dropped without a word.
 */
@Composable
fun rememberCameraShot(): MutableState<File?> = rememberSaveable { mutableStateOf<File?>(null) }
