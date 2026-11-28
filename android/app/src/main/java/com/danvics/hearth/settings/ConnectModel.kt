package com.danvics.hearth.settings

import android.util.Log
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.DeviceGrant
import com.danvics.hearth.core.GrantState
import com.danvics.hearth.core.HearthInterface
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Where connecting the device for sync stands. */
sealed interface ConnectState {
    /** Not connected, nothing under way. */
    data object Idle : ConnectState

    /** Hearth's page is open; [code] is shown when the grant has one. */
    data class Waiting(val code: String) : ConnectState

    /** Connected as [deviceId]. */
    data class Connected(val deviceId: String) : ConnectState

    /** The person did not approve. */
    data object Denied : ConnectState

    /** The grant ran out. */
    data object Expired : ConnectState

    /** No browser on the device to show Hearth's page. */
    data object NoBrowser : ConnectState

    /** Hearth refused, in its words. */
    data class Failed(val message: String) : ConnectState
}

/**
 * Connecting this device for sync: the core starts a device grant, the
 * person approves it on Hearth's page in a browser tab, and this polls at
 * the grant's interval until it is connected, denied or expired. A poll
 * that finds Hearth unreachable is tried again at the next interval.
 */
class ConnectModel(private val core: HearthInterface) : ViewModel() {
    private val state = MutableStateFlow<ConnectState>(core.syncDevice()?.let { ConnectState.Connected(it) } ?: ConnectState.Idle)
    private var job: Job? = null

    /** The current state. */
    val connect: StateFlow<ConnectState> = state.asStateFlow()

    /** Starts a grant for [deviceName]; [openPage] shows Hearth's page
     *  and answers false when nothing on the device can. */
    fun start(deviceName: String, openPage: (String) -> Boolean) {
        if (job?.isActive == true) return
        job = viewModelScope.launch {
            try {
                val g = core.connectDeviceBegin(deviceName)
                if (!openPage(g.verifyUrl)) {
                    state.value = ConnectState.NoBrowser
                    return@launch
                }
                state.value = ConnectState.Waiting(g.code)
                state.value = poll(g)
            } catch (e: CoreException.Offline) {
                state.value = ConnectState.Failed("")
            } catch (e: CoreException) {
                Log.w("hearth.connect", "grant", e)
                state.value = ConnectState.Failed(e.words())
            }
        }
    }

    /** Stops waiting. */
    fun cancel() {
        job?.cancel()
        state.value = ConnectState.Idle
    }

    private suspend fun poll(g: DeviceGrant): ConnectState {
        val interval = g.interval.toLong().coerceAtLeast(1) * 1000
        while (true) {
            delay(interval)
            val s = try {
                core.connectDevicePoll()
            } catch (e: CoreException.Offline) {
                continue
            }
            when (s) {
                is GrantState.Pending -> continue
                is GrantState.Connected -> return ConnectState.Connected(s.deviceId)
                is GrantState.Denied -> return ConnectState.Denied
                is GrantState.Expired -> return ConnectState.Expired
            }
        }
    }
}
