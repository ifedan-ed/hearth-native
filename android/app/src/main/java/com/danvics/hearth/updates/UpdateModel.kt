package com.danvics.hearth.updates

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.Update
import com.danvics.hearth.core.UpdaterInterface
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Where an update offered by Hearth stands. */
sealed interface UpdateState {
    /** Nothing newer (or not checked yet, or the check failed). */
    data object None : UpdateState

    /** A newer signed build is on offer. */
    data class Available(val update: Update) : UpdateState

    /** Its file is being downloaded and checked. */
    data class Downloading(val update: Update) : UpdateState

    /** The checked file went to the system's installer, which asks the
     *  person (and may still be cancelled there). */
    data class Installing(val update: Update) : UpdateState

    /** The download or the hand-over failed; Update may be tried again.
     *  [reason] is for tests and debugging, never shown (label only). */
    data class Failed(val update: Update, val reason: String) : UpdateState
}

/** Hands a checked build's file to the system's installer. */
fun interface Installer {
    /** Starts installing the APK at [path]; the system confirms with the
     *  person. Throws when the system refuses to start a session. */
    fun install(path: String)
}

/**
 * The in-app updater's screen state (docs/decisions.md, "In-app
 * updates"): the core checks Hearth's signed manifest ([check], at start
 * and when the app comes back; the core asks Hearth once a day after it
 * answered, and again after its wait while it has not) and, on [install], downloads the build and checks its size and SHA-256
 * before [installer] sees it. Nothing installs without the system's own
 * confirmation. Google Play's build has no model (Distribution).
 */
class UpdateModel(
    private val updater: UpdaterInterface,
    private val installer: Installer,
    /** The updater's own folder (the core empties it before a download). */
    private val dir: String,
) : ViewModel() {
    private val state = MutableStateFlow<UpdateState>(UpdateState.None)
    /** The check under way, and the download and hand-over under way: two
     *  jobs, so a tap on Update never waits for (or is lost to) a check. */
    private var checking: Job? = null
    private var installing: Job? = null
    /** The check waiting to try again after Hearth gave no answer. */
    private var retry: Job? = null

    /** The current state. */
    val update: StateFlow<UpdateState> = state.asStateFlow()

    /** Asks the core for the build on offer; quiet, as the core is. Its
     *  answer never replaces a download or an installation under way. When
     *  Hearth gave no answer (offline, or restarting), it checks again by
     *  itself after the core's wait, so the offer is not lost until the
     *  next start. The job that does it (or the one already under way). */
    fun check(): Job {
        checking?.takeIf { it.isActive }?.let { return it }
        retry?.cancel()
        return viewModelScope.launch {
            val offered = updater.check()
            updater.retryInMs()?.let { ms ->
                retry = viewModelScope.launch {
                    delay(ms.toLong())
                    check()
                }
            }
            if (state.value is UpdateState.Downloading || state.value is UpdateState.Installing) return@launch
            state.value = offered?.let(UpdateState::Available) ?: UpdateState.None
        }.also { checking = it }
    }

    /** Downloads the build on offer, checked by the core, and hands it to
     *  the system's installer. */
    fun install() {
        val offered = when (val s = state.value) {
            is UpdateState.Available -> s.update
            is UpdateState.Failed -> s.update
            else -> return
        }
        if (installing?.isActive == true) return
        // Set before the job starts, so a check ending meanwhile leaves it.
        state.value = UpdateState.Downloading(offered)
        installing = viewModelScope.launch {
            state.value = try {
                installer.install(updater.download(dir))
                UpdateState.Installing(offered)
            } catch (e: CoreException) {
                UpdateState.Failed(offered, "download: ${e.message}")
            } catch (e: java.io.IOException) {
                UpdateState.Failed(offered, "installer: ${e.message}")
            } catch (e: SecurityException) {
                UpdateState.Failed(offered, "installer: ${e.message}")
            }
        }
    }

    /** The system's installer ended without installing (cancelled, or
     *  refused: another key, a broken package): offered again. */
    fun installEnded() {
        val s = state.value
        if (s is UpdateState.Installing) state.value = UpdateState.Available(s.update)
    }
}
