package com.danvics.hearth

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.accounts.SystemAccount
import com.danvics.hearth.core.SignInStep
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.net.URI

/**
 * Hearth's contacts and calendars on a phone against a real Hearth
 * (ci/lanes/android.sh live, HN_ONLY=dav), with the temporary account
 * the lane hands over (/data/local/tmp/hearth-live: username, password).
 * The lane put a contact (Live Hearth Contact) and an event (Live Hearth
 * Event) on Hearth beforehand; this adds the system account, checks they
 * reached the system's stores, and makes a contact (Live Phone Contact)
 * and an event (Live Phone Event, 2026-12-02 15:00 Europe/London) on the
 * phone that the lane then looks for on Hearth. The account is left on
 * the phone for the lane's screenshots of the system's apps.
 */
@RunWith(AndroidJUnit4::class)
class LiveDav {
    @Test
    fun bothWaysWithLiveHearth() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val (user, password) = Device.readShell("cat /data/local/tmp/hearth-live").lines()
        DavDevice.grant()
        val core = Device.services().hearth
        runBlocking {
            Device.signedOut()
            check(core.signIn(user, password) is SignInStep.SignedIn) { "not signed in" }
        }
        SystemAccount.find(ctx)?.let { SystemAccount.remove(ctx, it) }
        val info = runBlocking { core.davAccountCreate("Live check") }
        val me = core.account()!!
        val account = SystemAccount.add(ctx, me.userId, info, URI(Device.origin).host)
        DavDevice.waitForSync(account)
        val r = ctx.contentResolver
        assertNotNull("Hearth's contact reached the phone", DavDevice.rawContact(r, account, "Live Hearth Contact"))
        val cal = DavDevice.calendars(r, account).values.first()
        assertNotNull("Hearth's event reached the phone", DavDevice.event(r, cal, "Live Hearth Event"))

        val phoneContact = DavDevice.newContact(r, account, "Live Phone Contact", "+44 20 7946 0123")
        val phoneEvent = DavDevice.newEvent(r, cal, "Live Phone Event", 1_796_223_600_000L, 1_796_227_200_000L, "Europe/London")
        DavDevice.syncAndWait(account)
        assertTrue("the phone's contact is on Hearth", DavDevice.sourceId(r, phoneContact) != null)
        assertTrue("the phone's event is on Hearth", DavDevice.eventSyncId(r, phoneEvent) != null)
    }
}
