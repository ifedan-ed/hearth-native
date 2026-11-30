package com.danvics.hearth.accounts

import android.app.Application
import android.content.ContentResolver
import android.content.Context
import android.content.SyncStatusObserver
import android.util.Log
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.Account as HearthAccount
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.net.URI

/** Where Hearth's contacts and calendars on the device stand. */
sealed interface SystemAccountState {
    /** Not on the device. */
    data object Off : SystemAccountState

    /** On the device; [syncing] while a sync runs; [last] when the last
     *  sync of both stores ended (null before one), [failed] if either of
     *  them did not go through. */
    data class On(val name: String, val syncing: Boolean, val last: Long?, val failed: Boolean) : SystemAccountState

    /** Being added or removed. */
    data object Working : SystemAccountState

    /** Hearth refused or could not be reached, in its words (empty: not
     *  reachable). */
    data class Failed(val message: String) : SystemAccountState
}

/**
 * Adding and removing Hearth's system account (Home's offer, Settings):
 * Add makes an app password for this device through the app's session
 * and puts it in the account (SystemAccount.add), which then syncs on
 * its own; Remove revokes the app password on Hearth first, then takes
 * the account (and the contacts and calendars it brought) off the
 * device. An app password revoked on the web takes the account off at
 * the next look ([check]).
 */
class SystemAccountModel(
    app: Application,
    private val core: HearthInterface,
    private val account: HearthAccount,
    private val origin: String,
) : AndroidViewModel(app) {
    private val context: Context get() = getApplication()
    private val state = MutableStateFlow(current())

    /** The current state. */
    val accountState: StateFlow<SystemAccountState> = state.asStateFlow()

    /** Android's sync status changes, read into [state] while the model lives. */
    private val observer = SyncStatusObserver { if (state.value is SystemAccountState.On) state.value = current() }
    private val handle = ContentResolver.addStatusChangeListener(
        ContentResolver.SYNC_OBSERVER_TYPE_ACTIVE or ContentResolver.SYNC_OBSERVER_TYPE_PENDING, observer,
    )

    override fun onCleared() = ContentResolver.removeStatusChangeListener(handle)

    /** Whether Home's offer is still to be shown (once per account). */
    fun offerDue(): Boolean = SystemAccount.find(context) == null && !prefs().getBoolean(offerKey(), false)

    /** The offer was answered (Add or Not now): not shown again. */
    fun offerSeen() = prefs().edit().putBoolean(offerKey(), true).apply()

    /** Adds the account (the permissions are granted by then). */
    fun add(deviceName: String) {
        if (state.value == SystemAccountState.Working) return
        state.value = SystemAccountState.Working
        viewModelScope.launch {
            state.value = try {
                val info = core.davAccountCreate(deviceName)
                withContext(Dispatchers.IO) { SystemAccount.add(context, account.userId, info, URI(origin).host) }
                offerSeen()
                current()
            } catch (e: CoreException.Offline) {
                SystemAccountState.Failed("")
            } catch (e: CoreException) {
                Log.w(TAG, "add", e)
                SystemAccountState.Failed(e.words())
            }
        }
    }

    /** Revokes the app password and takes the account off the device. */
    fun remove() {
        val a = SystemAccount.find(context) ?: return
        state.value = SystemAccountState.Working
        viewModelScope.launch {
            state.value = try {
                SystemAccount.appPasswordId(context, a)?.let { core.davAccountRevoke(it) }
                // The screen says what the device holds, not what was asked.
                if (withContext(Dispatchers.IO) { SystemAccount.remove(context, a) }) current() else SystemAccountState.Failed("")
            } catch (e: CoreException.Offline) {
                SystemAccountState.Failed("")
            } catch (e: CoreException) {
                Log.w(TAG, "remove", e)
                SystemAccountState.Failed(e.words())
            }
        }
    }

    /**
     * Before signing out: the app password is revoked while the session
     * can still do it (Hearth not reachable leaves it for the person to
     * revoke on the web; it is logged), and the account leaves the device.
     */
    suspend fun leave() {
        val a = SystemAccount.find(context) ?: return
        try {
            SystemAccount.appPasswordId(context, a)?.let { core.davAccountRevoke(it) }
        } catch (e: CoreException) {
            Log.w(TAG, "revoke at sign-out", e)
        }
        withContext(Dispatchers.IO) { SystemAccount.remove(context, a) }
        state.value = SystemAccountState.Off
    }

    /** Asks for a sync now. */
    fun syncNow() {
        SystemAccount.find(context)?.let { SystemAccount.syncNow(context, it) }
    }

    /** Takes the account off when its app password is gone from Hearth
     *  (revoked on the web); Hearth not reachable changes nothing. */
    fun check() {
        val a = SystemAccount.find(context) ?: return
        SystemAccount.enable(context, a)
        val id = SystemAccount.appPasswordId(context, a) ?: return
        viewModelScope.launch {
            try {
                if (!core.davAccountExists(id)) {
                    withContext(Dispatchers.IO) { SystemAccount.remove(context, a) }
                    state.value = SystemAccountState.Off
                }
            } catch (e: CoreException) {
                Log.i(TAG, "check", e)
            }
        }
    }

    private fun current(): SystemAccountState {
        val a = SystemAccount.find(context) ?: return SystemAccountState.Off
        val ends = SystemAccount.authorities(context).map { SystemAccount.lastSync(context, a, it) }
        val last = if (ends.all { it != null }) ends.minOf { it!!.ended } else null
        return SystemAccountState.On(a.name, SystemAccount.syncing(context, a), last, ends.any { it?.ok == false })
    }

    private fun prefs() = context.getSharedPreferences("accounts", Context.MODE_PRIVATE)

    private fun offerKey() = "offer-seen:${account.userId}"

    companion object {
        private const val TAG = "hearth.accounts"
    }
}
