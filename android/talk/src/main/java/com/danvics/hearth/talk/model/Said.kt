package com.danvics.hearth.talk.model

import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException

/** Why something failed, as a person reads it: the core's own words for an
 *  error of its (its `message` is the binding's, with the field's name). */
fun Throwable.said(): String = (this as? CoreException)?.words() ?: message.orEmpty()
