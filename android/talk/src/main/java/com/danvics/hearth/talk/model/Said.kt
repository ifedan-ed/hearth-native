package com.danvics.hearth.talk.model

import android.content.Context
import android.widget.Toast
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException

/** Why something failed, as a person reads it: the core's own words for an
 *  error of its (its `message` is the binding's, with the field's name). */
fun Throwable.said(): String = (this as? CoreException)?.words() ?: message.orEmpty()

/** Says why something was not done; [why] is empty when Hearth was not
 *  reachable. */
fun sayNotDone(context: Context, why: String) =
    Toast.makeText(context, why.ifEmpty { context.getString(com.danvics.hearth.shared.R.string.error_offline) }, Toast.LENGTH_LONG).show()
