package com.danvics.hearth.core

import com.danvics.hearth.StandIn
import com.danvics.hearth.testCore
import com.danvics.hearth.files.FolderRows.Companion.BY_NAME
import kotlinx.coroutines.runBlocking
import org.junit.AfterClass
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.BeforeClass
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/**
 * The generated bindings over the host's build of the core, against the
 * stand-in Hearth: what the app's screens call, end to end, with the
 * app's own secret store.
 */
class CoreBindingsTest {
    @get:Rule val tmp = TemporaryFolder()

    @Test
    fun signInListAndPage() = runBlocking {
        val h = testCore(standIn.origin, tmp.root)
        assertNull(h.restoreKept())
        val step = h.signIn("demo", "demo")
        val account = (step as SignInStep.SignedIn).account
        assertEquals("Demo Person", account.displayName)
        assertEquals("#0f6cbd", account.primary)
        assertEquals(listOf("files", "photos", "mail"), account.apps.take(3).map { it.id })

        assertEquals(0uL, h.folderCount("/"))
        assertTrue(h.refreshFolder("/"))
        assertEquals(7uL, h.folderCount("/"))
        val names = h.folderPage("/", BY_NAME, 0u, 10u).map { it.name }
        assertEquals(listOf("Big", "Documents", "Notes", "Photos"), names.take(4))

        h.refreshFolder("/Big")
        assertEquals(10_000uL, h.folderCount("/Big"))
        val page = h.folderPage("/Big", BY_NAME, 9_990u, 100u)
        assertEquals(10, page.size)
        assertTrue("folders first", h.folderPage("/Big", BY_NAME, 0u, 1u)[0].isDir)
        h.close()

        // A new process opens the kept session from the device alone
        // (restoreKept asks Hearth nothing).
        val again = testCore(standIn.origin, tmp.root)
        assertEquals("demo", again.restoreKept()?.username)
        assertEquals(7uL, again.folderCount("/"))
        again.close()

        // A core made for another server never reads that session.
        val elsewhere = testCore("http://127.0.0.1:9", tmp.root)
        assertNull(elsewhere.restoreKept())
        elsewhere.close()
    }

    @Test
    fun twoFactorWithAWrongCodeFirst() = runBlocking {
        val h = testCore(standIn.origin, tmp.root)
        val step = h.signIn("twofa", "twofa") as SignInStep.SecondFactor
        assertEquals(listOf("totp", "backup_code"), step.methods)
        try {
            h.secondFactor(CodeMethod.TOTP, "000000")
            fail("a wrong code signed in")
        } catch (e: CoreException.Refused) {
            assertEquals("Wrong code", e.reason)
        }
        val done = h.secondFactor(CodeMethod.TOTP, "123 456") as SignInStep.SignedIn
        assertEquals("twofa", done.account.username)
        h.signOut()
        assertNull(h.account())
        h.close()
    }

    @Test
    fun aWrongPasswordIsHearthsWords() = runBlocking {
        val h = testCore(standIn.origin, tmp.root)
        try {
            h.signIn("demo", "nope")
            fail("signed in")
        } catch (e: CoreException.Refused) {
            assertEquals(401.toUShort(), e.status)
            assertEquals("Wrong username or password", e.reason)
        }
        h.close()
    }

    @Test
    fun unreachableIsOffline() = runBlocking {
        val h = testCore("http://127.0.0.1:9", tmp.root)
        try {
            h.signIn("demo", "demo")
            fail("signed in")
        } catch (e: CoreException.Offline) {
            // as expected
        }
        h.close()
    }

    @Test
    fun paletteKeepsTheAccentReadable() {
        val p = paletteOf("#ffff00")
        assertTrue(p.accent != "#ffff00")
        assertEquals("#ffffff", p.accentText)
    }

    companion object {
        private lateinit var standIn: StandIn

        @JvmStatic @BeforeClass
        fun start() {
            standIn = StandIn()
        }

        @JvmStatic @AfterClass
        fun stop() = standIn.close()
    }
}
