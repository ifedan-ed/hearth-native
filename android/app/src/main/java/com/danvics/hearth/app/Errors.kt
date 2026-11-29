package com.danvics.hearth.app

import com.danvics.hearth.core.CoreException

/** Hearth's own words for a refusal (shown in place), or what went wrong. */
fun CoreException.words(): String = when (this) {
    is CoreException.Refused -> reason
    is CoreException.Internal -> detail
    // The rest are states the screens show themselves, not messages.
    is CoreException.Offline, is CoreException.SignedOut, is CoreException.UpdateRequired, is CoreException.Wiped -> ""
}
