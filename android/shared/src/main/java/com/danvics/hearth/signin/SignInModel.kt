package com.danvics.hearth.signin

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.Account
import com.danvics.hearth.core.CodeMethod
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.SignInLink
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

    /** No browser to open the server's sign-in page in. */
    data object NoBrowser : SignInError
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
    /** Signing in with a mailed code instead of the password. */
    val email: EmailStep? = null,
    /** A mailed link that was started on another device. */
    val otherDevice: OtherDevice? = null,
) {
    /** The second step is shown. */
    val secondStep: Boolean get() = factors.isNotEmpty()
}

/** The mailed-code sign-in: the address, and whether the code was sent. */
data class EmailStep(val address: String = "", val sent: Boolean = false)

/** A mailed link opened here but started elsewhere: its [code], shown
 *  so the person can type it there, or sign in here instead. */
data class OtherDevice(val address: String, val code: String)

/** What a finished sign-in leads to. */
interface SignInOutcome {
    /** Signed in. */
    fun signedIn(account: Account)

    /** Hearth needs a newer app. */
    fun updateRequired()
}

/**
 * Sign-in: a password, then a second factor when the account has one (an
 * authenticator code, a backup code, a passkey), or a passkey alone, or the
 * server's own page in the browser ([webSignIn]). Each step is one core
 * call; this model only keeps what was typed and what went wrong. [client]
 * is the app as Hearth knows it there: "hearth" or "talk".
 */
class SignInModel(private val core: HearthInterface, private val outcome: SignInOutcome, private val client: String) : ViewModel() {
    private val state = MutableStateFlow(SignInUi())

    /** The screen's state. */
    val ui: StateFlow<SignInUi> = state.asStateFlow()

    fun setLogin(v: String) = state.update { it.copy(login = v, error = null) }
    fun setPassword(v: String) = state.update { it.copy(password = v, error = null) }
    fun setCode(v: String) = state.update { it.copy(code = v, error = null) }
    fun choose(f: Factor) = state.update { it.copy(factor = f, code = "", error = null) }

    /** Step one. */
    /** Signs in with the one-time code Hearth handed over (Handoff). */
    fun handoff(code: String) = attempt { core.signInHandoff(code) }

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

    /** Step two with a passkey; on the server's page the whole sign-in is
     *  done there, passkey and all. */
    fun secondFactorPasskey(prompt: PasskeyPrompt, ways: PasskeyWays, browser: PageOpener) = attempt {
        askHereOrThere(ways, browser) {
            val request = core.secondFactorPasskeyBegin()
            prompt.get(request.requestJson)?.let { core.secondFactorPasskeyFinish(it) }
        }
    }

    /** A passkey alone, instead of the password. */
    fun passkeyAlone(prompt: PasskeyPrompt, ways: PasskeyWays, browser: PageOpener) = attempt {
        askHereOrThere(ways, browser) {
            val request = core.passkeyBegin()
            prompt.get(request.requestJson)?.let { core.passkeyFinish(request.id, it) }
        }
    }

    /**
     * The passkey asked for by the app ([here]) where the server lets it,
     * else on the server's page. Also there when the device itself cannot:
     * no Google Play services or other passkey provider, no passkey in it, or
     * Google unable to read the server's assetlinks.json (a server only its
     * own network reaches). A person who closes the prompt has answered:
     * nothing further opens.
     */
    private suspend fun askHereOrThere(ways: PasskeyWays, browser: PageOpener, here: suspend () -> SignInStep?): SignInStep? {
        val page = ways.web?.takeIf { it.passkeys }
        // An older server, asked by the app or not at all.
        if (ways.native || page == null) {
            try {
                return here()
            } catch (e: PasskeyUnavailable) {
                if (page == null) throw e
            }
        }
        return onThePage(browser)
    }

    /** Signs in on the server's own page, in any way it has (the
     *  organisation's sign-in among them). */
    fun webSignIn(browser: PageOpener) = attempt { onThePage(browser) }

    /** Opens the page; the sign-in goes on when the browser comes back
     *  ([webAnswer]). Nothing waits meanwhile: a person who comes back by
     *  themselves finds the form as it was. */
    private suspend fun onThePage(browser: PageOpener): SignInStep? {
        if (!browser.open(core.webSignInBegin(client))) throw NoBrowser()
        return null
    }

    /** The browser came back to the app with [url] (SignInReturn). Who
     *  signs in was decided there, out of the app's sight: [onSignedIn] says
     *  who it was. */
    fun webAnswer(url: String, onSignedIn: (Account) -> Unit) = attempt {
        core.webSignInFinish(url).also { if (it is SignInStep.SignedIn) onSignedIn(it.account) }
    }

    /** From the second step back to the password. */
    fun back() {
        core.cancelSignIn()
        state.update { SignInUi(login = it.login) }
    }

    /** The mailed-code way in, instead of the password. */
    fun useEmail() = state.update { SignInUi(email = EmailStep(address = it.login.takeIf { l -> '@' in l }.orEmpty())) }

    fun setAddress(v: String) = state.update { it.copy(email = EmailStep(address = v), code = "", error = null) }

    /** Mails a code (and its link) to the address. */
    fun sendCode() {
        val e = state.value.email ?: return
        if (e.address.isBlank()) return
        perform {
            core.emailCodeStart(e.address.trim())
            state.update { it.copy(busy = false, email = e.copy(sent = true)) }
        }
    }

    /** Signs in with the mailed code typed here. */
    fun submitEmailCode() {
        val s = state.value
        val e = s.email ?: return
        if (s.busy || s.code.isBlank()) return
        attempt { core.emailCodeVerify(e.address.trim(), s.code.trim()) }
    }

    /**
     * A mailed sign-in link was opened (LinkRoute.SignIn). Started on this
     * device, it signs in at once (or asks the second factor); started on
     * another, its code is shown with "Sign in here".
     */
    fun openLink(url: String) = perform {
        when (val l = core.signInLink(url)) {
            is SignInLink.SignedIn -> apply(SignInStep.SignedIn(l.account))
            is SignInLink.SecondFactor -> apply(SignInStep.SecondFactor(l.methods))
            is SignInLink.OtherDevice -> state.value = SignInUi(otherDevice = OtherDevice(l.address, l.code))
        }
    }

    /** The other device's link, used on this one. */
    fun signInHere() {
        val o = state.value.otherDevice ?: return
        attempt { core.signInLinkHere(o.address, o.code) }
    }

    /** Back to the password from the mailed code or another device's link. */
    fun start() = state.update { SignInUi(login = it.login) }

    /** Runs one step; null from [step] means the person cancelled it. */
    private fun attempt(step: suspend () -> SignInStep?) = perform {
        val r = step()
        if (r == null) state.update { it.copy(busy = false) } else apply(r)
    }

    /** What a step led to: signed in, or the second factor. */
    private fun apply(r: SignInStep) {
        when (r) {
            is SignInStep.SignedIn -> {
                state.value = SignInUi()
                outcome.signedIn(r.account)
            }
            is SignInStep.SecondFactor -> {
                val factors = Factor.of(r.methods)
                state.update {
                    it.copy(busy = false, password = "", factors = factors, factor = factors.firstOrNull() ?: Factor.Totp, code = "", email = null, otherDevice = null)
                }
            }
        }
    }

    /** Runs [work] (one or more core calls) with the screen busy, and words
     *  what went wrong. [work] ends the busy state itself. */
    private fun perform(work: suspend () -> Unit) {
        if (state.value.busy) return
        state.update { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            try {
                work()
            } catch (e: CoreException.UpdateRequired) {
                state.update { it.copy(busy = false) }
                outcome.updateRequired()
            } catch (e: CoreException.Offline) {
                state.update { it.copy(busy = false, error = SignInError.Offline) }
            } catch (e: PasskeyUnavailable) {
                state.update { it.copy(busy = false, error = SignInError.PasskeyUnavailable) }
            } catch (e: NoBrowser) {
                state.update { it.copy(busy = false, error = SignInError.NoBrowser) }
            } catch (e: CoreException) {
                state.update { it.copy(busy = false, error = SignInError.Hearth(e.words())) }
            }
        }
    }
}
