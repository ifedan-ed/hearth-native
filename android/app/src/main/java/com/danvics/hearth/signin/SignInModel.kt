package com.danvics.hearth.signin

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.Account
import com.danvics.hearth.core.CodeMethod
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.SignInStep
import com.danvics.hearth.platform.PasskeyPrompt
import com.danvics.hearth.platform.PasskeyUnavailable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** A second factor's kind, as Hearth names it in `pending`. */
enum class Factor(val wire: String) {
    Totp("totp"),
    BackupCode("backup_code"),
    Passkey("passkey");

    companion object {
        /** The kinds Hearth listed that this app knows, in this order. */
        fun of(methods: List<String>): List<Factor> = entries.filter { it.wire in methods }
    }
}

/** Why a step failed, for the screen to word. */
sealed interface SignInError {
    /** Hearth's own message (wrong password, wrong code). */
    data class Hearth(val message: String) : SignInError

    /** Hearth is not reachable. */
    data object Offline : SignInError

    /** No passkey could be used. */
    data object PasskeyUnavailable : SignInError
}

/** The sign-in screen's state. */
data class SignInUi(
    val login: String = "",
    val password: String = "",
    /** The second factors offered; empty while the password is asked. */
    val factors: List<Factor> = emptyList(),
    val factor: Factor = Factor.Totp,
    val code: String = "",
    val busy: Boolean = false,
    val error: SignInError? = null,
) {
    /** The second step is shown. */
    val secondStep: Boolean get() = factors.isNotEmpty()
}

/** What a finished sign-in leads to. */
interface SignInOutcome {
    /** Signed in. */
    fun signedIn(account: Account)

    /** Hearth needs a newer app. */
    fun updateRequired()
}

/**
 * Sign-in: a password, then a second factor when the account has one (an
 * authenticator code, a backup code, a passkey), or a passkey alone. Each
 * step is one core call; this model only keeps what was typed and what
 * went wrong.
 */
class SignInModel(private val core: HearthInterface, private val outcome: SignInOutcome) : ViewModel() {
    private val state = MutableStateFlow(SignInUi())

    /** The screen's state. */
    val ui: StateFlow<SignInUi> = state.asStateFlow()

    fun setLogin(v: String) = state.update { it.copy(login = v, error = null) }
    fun setPassword(v: String) = state.update { it.copy(password = v, error = null) }
    fun setCode(v: String) = state.update { it.copy(code = v, error = null) }
    fun choose(f: Factor) = state.update { it.copy(factor = f, code = "", error = null) }

    /** Step one. */
    fun submitPassword() {
        val s = state.value
        if (s.busy || s.login.isBlank() || s.password.isEmpty()) return
        attempt { core.signIn(s.login.trim(), s.password) }
    }

    /** Step two with a code. */
    fun submitCode() {
        val s = state.value
        if (s.busy || s.code.isBlank()) return
        val method = if (s.factor == Factor.BackupCode) CodeMethod.BACKUP_CODE else CodeMethod.TOTP
        attempt { core.secondFactor(method, s.code) }
    }

    /** Step two with a passkey. */
    fun secondFactorPasskey(prompt: PasskeyPrompt) = attempt {
        val request = core.secondFactorPasskeyBegin()
        val answer = prompt.get(request.requestJson) ?: return@attempt null
        core.secondFactorPasskeyFinish(answer)
    }

    /** A passkey alone, instead of the password. */
    fun passkeyAlone(prompt: PasskeyPrompt) = attempt {
        val request = core.passkeyBegin()
        val answer = prompt.get(request.requestJson) ?: return@attempt null
        core.passkeyFinish(request.id, answer)
    }

    /** From the second step back to the password. */
    fun back() {
        core.cancelSignIn()
        state.update { SignInUi(login = it.login) }
    }

    /** Runs one step; null from [step] means the person cancelled it. */
    private fun attempt(step: suspend () -> SignInStep?) {
        if (state.value.busy) return
        state.update { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            try {
                when (val r = step()) {
                    null -> state.update { it.copy(busy = false) }
                    is SignInStep.SignedIn -> {
                        state.value = SignInUi()
                        outcome.signedIn(r.account)
                    }
                    is SignInStep.SecondFactor -> {
                        val factors = Factor.of(r.methods)
                        state.update { it.copy(busy = false, password = "", factors = factors, factor = factors.firstOrNull() ?: Factor.Totp, code = "") }
                    }
                }
            } catch (e: CoreException.UpdateRequired) {
                state.update { it.copy(busy = false) }
                outcome.updateRequired()
            } catch (e: CoreException.Offline) {
                state.update { it.copy(busy = false, error = SignInError.Offline) }
            } catch (e: PasskeyUnavailable) {
                state.update { it.copy(busy = false, error = SignInError.PasskeyUnavailable) }
            } catch (e: CoreException) {
                state.update { it.copy(busy = false, error = SignInError.Hearth(e.words())) }
            }
        }
    }
}
