package com.danvics.hearth

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.accounts.SystemAccount
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Not a check of its own: leaves the system account added and synced
 * with the stand-in's contacts and calendar, so the lane can open the
 * system's Contacts and Calendar apps and keep their screens
 * (ci/lanes/android.sh, system_apps).
 */
@RunWith(AndroidJUnit4::class)
class DavShowcase {
    @Test
    fun addAndSync() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        DavDevice.grant()
        Device.resetStandin()
        val core = Device.signedInDemo()
        SystemAccount.find(ctx)?.let { SystemAccount.remove(ctx, it) }
        val info = runBlocking { core.davAccountCreate("Emulator") }
        val account = SystemAccount.add(ctx, 1, info, "127.0.0.1")
        DavDevice.waitForSync(account)
        assertNotNull(DavDevice.rawContact(ctx.contentResolver, account, "Ada Lovelace"))
    }
}
