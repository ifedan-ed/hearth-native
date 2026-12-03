package com.danvics.hearth.app

import android.util.Log
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.core.Account
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.signin.SignInOutcome
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Where the app is: signed out, signed in, or too old for Hearth. */
sealed interface SessionState {
    /** Sign-in is shown. */
    data object SignedOut : SessionState

    /**
     * Signed in; [offline] while Hearth has not answered the check.
     * [epoch] counts sign-ins in this activity: the screens' models are
     * keyed by it, so nothing of one session's screens outlives it.
     */
    data class SignedIn(val account: Account, val offline: Boolean, val epoch: Int) : SessionState

    /** Hearth needs a newer app. */
    data object UpdateRequired : SessionState
}

/**
 * The session for the whole activity. Its first state comes from the
 * device alone (the core's restoreKept), so the first frame is the Files
 * list from the cache; the check with Hearth (restore) follows.
 *
 * It never signs out by itself: only the person (signOut) or Hearth
 * (the core's signed_out, or restore finding the session gone) end it.
 */
class SessionModel(private val core: HearthInterface, events: CoreEvents) : ViewModel(), SignInOutcome {
    private var epoch = 0
    private val state = MutableStateFlow(first())

    /** The current state. */
    val session: StateFlow<SessionState> = state.asStateFlow()

    init {
        if (state.value is SessionState.SignedIn) viewModelScope.launch { check() }
        // Each way a session ends is logged (the flows' failures are read from it).
        viewModelScope.launch {
            events.signedOut.collect {
                Log.i(TAG, "signed out by Hearth (401)")
                state.value = SessionState.SignedOut
            }
        }
        viewModelScope.launch {
            events.wiped.collect {
                Log.i(TAG, "wiped by Hearth")
                state.value = SessionState.SignedOut
            }
        }
    }

    /** A sign-in finished. */
    override fun signedIn(account: Account) {
        Log.i(TAG, "signed in")
        state.value = SessionState.SignedIn(account, offline = false, epoch = ++epoch)
    }

    /** Hearth answered that this build is too old. */
    override fun updateRequired() {
        state.value = SessionState.UpdateRequired
    }

    /** The person signs out: Hearth is told and the device's data removed. */
    fun signOut() {
        viewModelScope.launch {
            core.signOut()
            state.value = SessionState.SignedOut
        }
    }

    private fun first(): SessionState = try {
        val kept = core.restoreKept()
        Timings.mark("start-restore-kept")
        kept?.let { SessionState.SignedIn(it, offline = true, epoch = epoch) } ?: SessionState.SignedOut
    } catch (e: CoreException) {
        // A broken store: sign-in is the way forward.
        Log.w(TAG, "restoreKept", e)
        SessionState.SignedOut
    }

    /** The kept session, checked with Hearth. */
    private suspend fun check() {
        try {
            // Off the main thread: the first poll of a core call does real
            // work (the async runtime, the request), and the first frame
            // must not wait for it.
            val r = withContext(Dispatchers.Default) { core.restore() }
            if (r.account == null) Log.i(TAG, "the kept session is gone on Hearth")
            state.value = r.account?.let { SessionState.SignedIn(it, r.offline, epoch) } ?: SessionState.SignedOut
        } catch (e: CoreException.UpdateRequired) {
            state.value = SessionState.UpdateRequired
        } catch (e: CoreException) {
            // Anything else leaves the person signed in with the cache.
            Log.w(TAG, "restore", e)
        }
    }

    private companion object {
        const val TAG = "hearth.session"
    }
}
