package com.danvics.hearth.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Where sending the problem report stands. */
sealed interface ReportState {
    data object Idle : ReportState
    data object Sending : ReportState

    /** Hearth has it. */
    data object Sent : ReportState

    /** Hearth cannot be reached: the system's share sheet is offered. */
    data object Offline : ReportState

    /** Hearth refused it, in its words. */
    data class Failed(val message: String) : ReportState
}

/**
 * Settings' Report a problem (Maintainer, 2026-12-01: one tap, no share sheet
 * first): the report goes to the Hearth the app is signed in to, which
 * keeps it 30 days for its administrators. With no network the row offers
 * the share sheet instead.
 */
class ProblemReporter(private val core: HearthInterface) : ViewModel() {
    private val state = MutableStateFlow<ReportState>(ReportState.Idle)

    /** The current state. */
    val report: StateFlow<ReportState> = state.asStateFlow()

    /** Sends [text] (Diagnostics' report) as from [device]. */
    fun send(device: String, text: String) {
        if (state.value == ReportState.Sending) return
        state.value = ReportState.Sending
        viewModelScope.launch {
            state.value = try {
                core.sendReport(device, text)
                ReportState.Sent
            } catch (e: CoreException.Offline) {
                ReportState.Offline
            } catch (e: CoreException) {
                ReportState.Failed(e.words())
            }
        }
    }
}
