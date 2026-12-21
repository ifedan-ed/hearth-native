package com.danvics.hearth.links

import androidx.lifecycle.ViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The link the activity was opened with (at a cold start or later, through
 * onNewIntent), until a screen has taken it. A Files link waits while the
 * person signs in and is followed after; a share's page needs no account.
 */
class LinkModel : ViewModel() {
    private val pending = MutableStateFlow<LinkRoute?>(null)

    /** The route not yet followed. */
    val route: StateFlow<LinkRoute?> = pending.asStateFlow()

    // A public link is handled before the signed-in shell. Defer at
    // the source so it cannot replace an editor before Back has saved.
    private val documents = mutableSetOf<Any>()
    private var waiting: LinkRoute? = null

    internal fun holdDocument(): Any = Any().also { documents.add(it) }

    internal fun releaseDocument(owner: Any, sameSession: Boolean) {
        if (!documents.remove(owner)) return
        if (!sameSession) waiting = null
        if (documents.isEmpty()) {
            waiting?.let { pending.value = it }
            waiting = null
        }
    }

    /** A link was opened; a newer one replaces one not yet followed. */
    fun offer(route: LinkRoute) {
        if (documents.isEmpty()) pending.value = route else waiting = route
    }

    /** [route] was followed (or its screen closed). */
    fun done(route: LinkRoute) {
        pending.compareAndSet(route, null)
    }
}
