package com.danvics.hearth.signin

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.Account
import com.danvics.hearth.testCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The sign-in steps through the model, against the stand-in. */
class SignInModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()
    private lateinit var standIn: StandIn

    private class Outcome : SignInOutcome {
        val account = CompletableDeferred<Account>()
        override fun signedIn(account: Account) {
            this.account.complete(account)
        }
        override fun updateRequired() = error("not expected")
    }

    @Before fun start() { standIn = StandIn() }
    @After fun stop() = standIn.close()

    @Test
    fun passwordThenBackupCode() = runBlocking {
        val outcome = Outcome()
        val m = SignInModel(testCore(standIn.origin, tmp.root), outcome, "hearth")
        m.setLogin(" twofa ")
        m.setPassword("twofa")
        m.submitPassword()
        val second = withTimeout(10_000) { m.ui.first { it.secondStep } }
        assertEquals(listOf(Factor.Totp, Factor.BackupCode), second.factors)
        assertEquals("", second.password)

        m.choose(Factor.BackupCode)
        m.setCode("wrong")
        m.submitCode()
        val wrong = withTimeout(10_000) { m.ui.first { it.error != null } }
        assertEquals(SignInError.Hearth("Wrong code"), wrong.error)

        m.setCode("backupcode")
        m.submitCode()
        assertEquals("twofa", withTimeout(10_000) { outcome.account.await() }.username)
    }

    @Test
    fun backReturnsToThePasswordKeepingTheLogin() = runBlocking {
        val m = SignInModel(testCore(standIn.origin, tmp.root), Outcome(), "hearth")
        m.setLogin("twofa")
        m.setPassword("twofa")
        m.submitPassword()
        withTimeout(10_000) { m.ui.first { it.secondStep } }
        m.back()
        val ui = m.ui.value
        assertTrue(!ui.secondStep)
        assertEquals("twofa", ui.login)
    }

    @Test
    fun mailedCodeTyped() = runBlocking {
        val outcome = Outcome()
        val m = SignInModel(testCore(standIn.origin, tmp.root), outcome, "hearth")
        m.useEmail()
        m.setAddress("demo@example.org")
        m.sendCode()
        withTimeout(10_000) { m.ui.first { it.email?.sent == true && !it.busy } }
        m.setCode("123456")
        m.submitEmailCode()
        assertEquals("demo", withTimeout(10_000) { outcome.account.await() }.username)
    }

    @Test
    fun mailedLinkHereSignsInAtOnce() = runBlocking {
        val outcome = Outcome()
        val m = SignInModel(testCore(standIn.origin, tmp.root), outcome, "hearth")
        m.useEmail()
        m.setAddress("demo@example.org")
        m.sendCode()
        withTimeout(10_000) { m.ui.first { it.email?.sent == true && !it.busy } }
        // A fresh stand-in: the first start's state is st-1.
        m.openLink("${standIn.origin}/app/signin/code#a=demo%40example.org&c=123456&s=st-1")
        assertEquals("demo", withTimeout(10_000) { outcome.account.await() }.username)
    }

    @Test
    fun mailedLinkFromElsewhereShowsTheCodeThenSignsInHere() = runBlocking {
        val outcome = Outcome()
        val m = SignInModel(testCore(standIn.origin, tmp.root), outcome, "hearth")
        m.openLink("${standIn.origin}/app/signin/code#a=demo%40example.org&c=123456&s=st-9")
        val other = withTimeout(10_000) { m.ui.first { it.otherDevice != null } }.otherDevice
        assertEquals(OtherDevice("demo@example.org", "123456"), other)
        m.signInHere()
        assertEquals("demo", withTimeout(10_000) { outcome.account.await() }.username)
    }

    /** The page's link [id], as the browser follows it. */
    private fun link(page: String, id: String): String =
        java.net.URI(page).toURL().readText().substringAfter("<a id=$id href=\"").substringBefore('"').replace("&amp;", "&")

    private val onThePage = PasskeyWays(native = false, web = WebSignIn(passkeys = true, sso = null))
    private val both = onThePage.copy(native = true)

    /** No passkey is asked for by the app on a server that does not let it:
     *  its page opens, and the browser's answer signs in. */
    @Test
    fun aServersOwnPageSignsIn() = runBlocking {
        val outcome = Outcome()
        val m = SignInModel(testCore(standIn.origin, tmp.root), outcome, "hearth")
        val opened = CompletableDeferred<String>()
        m.passkeyAlone({ error("the app may not ask here") }, onThePage) { opened.complete(it) }
        val page = withTimeout(10_000) { opened.await() }
        assertTrue(page, page.startsWith("${standIn.origin}/connect/app/"))
        withTimeout(10_000) { m.ui.first { !it.busy } }
        // Another app's link first: nothing happens, and the real one works.
        m.webAnswer("hearth://signin?code=x&state=guess&iss=${standIn.origin}") { error("nobody signed in") }
        withTimeout(10_000) { m.ui.first { !it.busy } }
        assertEquals(null, m.ui.value.error)
        val told = CompletableDeferred<String>()
        m.webAnswer(link(page, "allow")) { told.complete(it.username) }
        assertEquals("demo", withTimeout(10_000) { told.await() })
        assertEquals("demo", withTimeout(10_000) { outcome.account.await() }.username)
    }

    /** Cancel on the page leaves the form as it was, with no error. */
    @Test
    fun cancelOnThePageIsNoError() = runBlocking {
        val m = SignInModel(testCore(standIn.origin, tmp.root), Outcome(), "hearth")
        val opened = CompletableDeferred<String>()
        m.webSignIn { opened.complete(it) }
        val page = withTimeout(10_000) { opened.await() }
        withTimeout(10_000) { m.ui.first { !it.busy } }
        m.webAnswer(link(page, "cancel")) { error("nobody signed in") }
        withTimeout(10_000) { m.ui.first { !it.busy } }
        assertEquals(SignInUi(), m.ui.value)
    }

    /** Where the server lets the app ask, the app asks and no page opens. */
    @Test
    fun theAppAsksWhereItMay() = runBlocking {
        val outcome = Outcome()
        val m = SignInModel(testCore(standIn.origin, tmp.root), outcome, "hearth")
        m.passkeyAlone({ """{"id":"ZGVtbw","rawId":"ZGVtbw","type":"public-key","response":{}}""" }, both) { error("no page here") }
        assertEquals("demo", withTimeout(10_000) { outcome.account.await() }.username)
    }

    /** A device without Google Play services or a passkey provider goes to
     *  the page; one whose person closed the prompt does not. */
    @Test
    fun aDeviceThatCannotAskOpensThePage() = runBlocking {
        val m = SignInModel(testCore(standIn.origin, tmp.root), Outcome(), "hearth")
        val none = com.danvics.hearth.platform.PasskeyUnavailable(IllegalStateException("no provider"))
        val opened = CompletableDeferred<String>()
        m.passkeyAlone({ throw none }, both) { opened.complete(it) }
        withTimeout(10_000) { opened.await() }
        withTimeout(10_000) { m.ui.first { !it.busy } }
        assertEquals(null, m.ui.value.error)

        val asked = CompletableDeferred<Unit>()
        m.passkeyAlone({ asked.complete(Unit); null }, both) { error("the person closed the prompt") }
        withTimeout(10_000) { asked.await() }
        withTimeout(10_000) { m.ui.first { !it.busy } }
        assertEquals(null, m.ui.value.error)

        // An older server has no page: said so.
        m.passkeyAlone({ throw none }, PasskeyWays(native = true, web = null)) { error("no page") }
        assertEquals(SignInError.PasskeyUnavailable, withTimeout(10_000) { m.ui.first { it.error != null } }.error)
        // And a device with no browser either.
        m.webSignIn { false }
        assertEquals(SignInError.NoBrowser, withTimeout(10_000) { m.ui.first { it.error == SignInError.NoBrowser } }.error)
    }
}
