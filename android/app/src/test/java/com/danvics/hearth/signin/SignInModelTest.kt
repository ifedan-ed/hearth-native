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
        val m = SignInModel(testCore(standIn.origin, tmp.root), outcome)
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
        val m = SignInModel(testCore(standIn.origin, tmp.root), Outcome())
        m.setLogin("twofa")
        m.setPassword("twofa")
        m.submitPassword()
        withTimeout(10_000) { m.ui.first { it.secondStep } }
        m.back()
        val ui = m.ui.value
        assertTrue(!ui.secondStep)
        assertEquals("twofa", ui.login)
    }
}
