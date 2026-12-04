package com.danvics.hearth

import android.accounts.Account
import android.content.ContentResolver
import android.content.ContentUris
import android.content.ContentValues
import android.provider.CalendarContract
import android.provider.ContactsContract
import android.provider.ContactsContract.CommonDataKinds.Phone
import android.provider.ContactsContract.CommonDataKinds.StructuredName
import android.util.Base64
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.accounts.ContactsStore
import com.danvics.hearth.accounts.OpenTasks
import com.danvics.hearth.accounts.SystemAccount
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.DavAccountInfo
import com.danvics.hearth.core.DavSync
import com.danvics.hearth.core.HearthInterface
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.net.HttpURLConnection
import java.net.URL

/**
 * Hearth's contacts and calendars in Android's own stores, through the
 * real system account and its sync adapters (Android runs them; the test
 * asks for a sync and waits), against the stand-in: the first fill, an
 * edit and a new item on the device going up, an edit on Hearth coming
 * down, deletes both ways, a conflict merged, and removal taking it all
 * off the device. The stores are read and written as a contacts or
 * calendar app does (no sync-adapter flag: the edits are marked dirty).
 */
@RunWith(AndroidJUnit4::class)
class DavSyncTest {
    private val ctx = InstrumentationRegistry.getInstrumentation().targetContext
    private val resolver: ContentResolver = ctx.contentResolver
    private lateinit var core: HearthInterface
    private lateinit var info: DavAccountInfo
    private lateinit var account: Account

    @Before fun add() {
        DavDevice.grant()
        Device.resetStandin()
        core = Device.signedInDemo()
        SystemAccount.find(ctx)?.let { SystemAccount.remove(ctx, it) }
        info = runBlocking { core.davAccountCreate("Emulator") }
        account = SystemAccount.add(ctx, 1, info, "127.0.0.1")
        DavDevice.waitForSync(account)
    }

    @After fun remove() {
        SystemAccount.find(ctx)?.let { SystemAccount.remove(ctx, it) }
    }

    private val book = "/remote.php/dav/addressbooks/users/demo/contacts/"
    private val personal = "/remote.php/dav/calendars/demo/personal/"

    /**
     * An edit made while its contact's earlier edit is on its way to
     * Hearth is still sent afterwards: the sync's steps are taken one by
     * one here, with the second edit between reading the changes and
     * storing the outcome (which once marked the row clean, so the second
     * edit never left the phone).
     */
    @Test
    fun anEditMadeDuringASyncIsSentByTheNext() {
        // Android's own sync of contacts stays out of the steps below.
        ContentResolver.setSyncAutomatically(account, ContactsContract.AUTHORITY, false)
        val ada = DavDevice.rawContact(resolver, account, "Ada Lovelace")!!
        fun number(n: String) = resolver.update(
            ContactsContract.Data.CONTENT_URI,
            ContentValues().apply { put(Phone.NUMBER, n) },
            "${ContactsContract.Data.RAW_CONTACT_ID} = ? AND ${ContactsContract.Data.MIMETYPE} = ?",
            arrayOf(ada.toString(), Phone.CONTENT_ITEM_TYPE),
        )
        number("+44 20 7946 0001")
        val provider = resolver.acquireContentProviderClient(ContactsContract.AUTHORITY)!!
        try {
            val store = ContactsStore(provider, account)
            DavSync(SystemAccount.config(ctx, account)).use { sync ->
                runBlocking {
                    val cols = sync.collections().filter(store::accepts)
                    val col = cols.single { it.href == book }
                    val first = store.changes(col, cols, sync)
                    assertEquals("Ada's edit is to be sent", 1, first.size)
                    // Edited again while the first edit is on its way.
                    number("+44 20 7946 0002")
                    val out = sync.sync(col, store.want, first)
                    sync.confirm(out.id, store.apply(col, out))
                    assertTrue(dav("GET", "${book}ada.vcf").second.contains("+44 20 7946 0001"))
                    val second = store.changes(col, cols, sync)
                    assertEquals("the edit made meanwhile is still to be sent", 1, second.size)
                    val out2 = sync.sync(col, store.want, second)
                    sync.confirm(out2.id, store.apply(col, out2))
                    assertTrue("nothing is left to send", store.changes(col, cols, sync).isEmpty())
                }
            }
        } finally {
            provider.close()
        }
        val card = dav("GET", "${book}ada.vcf").second
        assertTrue(card, card.contains("+44 20 7946 0002"))
        assertEquals("+44 20 7946 0002", DavDevice.phones(resolver, ada).single())
    }

    @Test
    fun contactsBothWays() {
        // The first fill.
        val ada = DavDevice.rawContact(resolver, account, "Ada Lovelace")
        assertNotNull("Ada is in the system's contacts", ada)
        assertEquals("+44 20 7946 0000", DavDevice.phones(resolver, ada!!).single())

        // An edit on the device goes up; what the device has no field for stays.
        resolver.update(
            ContactsContract.Data.CONTENT_URI,
            ContentValues().apply { put(Phone.NUMBER, "+44 20 7946 0001") },
            "${ContactsContract.Data.RAW_CONTACT_ID} = ? AND ${ContactsContract.Data.MIMETYPE} = ?",
            arrayOf(ada.toString(), Phone.CONTENT_ITEM_TYPE),
        )
        // A contact made on the device goes up.
        val grace = DavDevice.newContact(resolver, account, "Grace Hopper", "+1 555 0100")
        DavDevice.syncAndWait(account)
        val adaCard = dav("GET", "${book}ada.vcf").second
        assertTrue(adaCard, adaCard.contains("+44 20 7946 0001"))
        assertTrue(adaCard, adaCard.contains("ORG:Analytical Engines"))
        val graceHref = DavDevice.sourceId(resolver, grace)
        assertNotNull("Grace has her resource", graceHref)
        assertTrue(dav("GET", graceHref!!).second.contains("FN:Grace Hopper"))

        // An edit on Hearth comes down.
        val (etag, card) = dav("GET", "${book}ada.vcf")
        dav("PUT", "${book}ada.vcf", card.replace("FN:Ada Lovelace", "FN:Ada King").replace("N:Lovelace;Ada", "N:King;Ada"), "If-Match" to etag)
        DavDevice.syncAndWait(account)
        assertNotNull(DavDevice.rawContact(resolver, account, "Ada King"))

        // A conflict: Hearth adds a title while the device changes the number.
        val (etag2, card2) = dav("GET", "${book}ada.vcf")
        dav("PUT", "${book}ada.vcf", card2.replace("END:VCARD", "TITLE:Countess\r\nEND:VCARD"), "If-Match" to etag2)
        resolver.update(
            ContactsContract.Data.CONTENT_URI,
            ContentValues().apply { put(Phone.NUMBER, "+44 20 7946 0002") },
            "${ContactsContract.Data.RAW_CONTACT_ID} = ? AND ${ContactsContract.Data.MIMETYPE} = ?",
            arrayOf(ada.toString(), Phone.CONTENT_ITEM_TYPE),
        )
        DavDevice.syncAndWait(account)
        val merged = dav("GET", "${book}ada.vcf").second
        assertTrue(merged, merged.contains("TITLE:Countess") && merged.contains("+44 20 7946 0002"))

        // Deletes, both ways.
        resolver.delete(ContentUris.withAppendedId(ContactsContract.RawContacts.CONTENT_URI, grace), null, null)
        val (etag3, _) = dav("GET", "${book}ada.vcf")
        dav("DELETE", "${book}ada.vcf", "", "If-Match" to etag3)
        DavDevice.syncAndWait(account)
        assertEquals("404", dav("GET", graceHref).first)
        assertNull(DavDevice.rawContact(resolver, account, "Ada King"))

        // Removed: the contacts leave the device with the account.
        DavDevice.newContact(resolver, account, "Left behind", "+1 555 0199")
        SystemAccount.remove(ctx, account)
        Thread.sleep(2000)
        assertNull(DavDevice.rawContact(resolver, account, "Left behind"))
    }

    @Test
    fun calendarsBothWays() {
        val cals = DavDevice.calendars(resolver, account)
        assertEquals("Personal is a calendar; the tasks-only list is not", listOf(personal), cals.keys.toList())
        val cal = cals.getValue(personal)
        // The first fill: the event, its time and reminder; the task in the
        // same calendar is not an event.
        val planning = DavDevice.event(resolver, cal, "Planning")
        assertNotNull(planning)
        assertEquals(1_796_115_600_000L, planning!!.start)
        assertEquals(listOf(10), DavDevice.reminders(resolver, planning.id))
        assertNull(DavDevice.event(resolver, cal, "Buy stamps"))

        // An event made on the device goes up, with its zone.
        val dentist = DavDevice.newEvent(resolver, cal, "Dentist", 1_796_306_400_000L, 1_796_308_200_000L, "Europe/London")
        // An edit on the device goes up.
        resolver.update(ContentUris.withAppendedId(CalendarContract.Events.CONTENT_URI, planning.id), ContentValues().apply { put(CalendarContract.Events.TITLE, "Planning (moved)") }, null, null)
        DavDevice.syncAndWait(account)
        val href = DavDevice.eventSyncId(resolver, dentist)
        assertNotNull("the new event has its resource", href)
        val ics = dav("GET", href!!).second
        assertTrue(ics, ics.contains("SUMMARY:Dentist") && ics.contains("DTSTART;TZID=Europe/London:20261203T140000"))
        val planningIcs = dav("GET", "${personal}planning.ics").second
        assertTrue(planningIcs, planningIcs.contains("SUMMARY:Planning (moved)") && planningIcs.contains("LOCATION:Room 1"))

        // A conflict: Hearth moves the room while the device renames it.
        val (etag, body) = dav("GET", "${personal}planning.ics")
        dav("PUT", "${personal}planning.ics", body.replace("LOCATION:Room 1", "LOCATION:Room 9"), "If-Match" to etag)
        resolver.update(ContentUris.withAppendedId(CalendarContract.Events.CONTENT_URI, planning.id), ContentValues().apply { put(CalendarContract.Events.TITLE, "Planning (final)") }, null, null)
        DavDevice.syncAndWait(account)
        val both = dav("GET", "${personal}planning.ics").second
        assertTrue(both, both.contains("SUMMARY:Planning (final)") && both.contains("LOCATION:Room 9"))
        assertEquals("Room 9", DavDevice.event(resolver, cal, "Planning (final)")!!.location)

        // Deletes, both ways.
        resolver.delete(ContentUris.withAppendedId(CalendarContract.Events.CONTENT_URI, dentist), null, null)
        val (etag2, _) = dav("GET", "${personal}planning.ics")
        dav("DELETE", "${personal}planning.ics", "", "If-Match" to etag2)
        DavDevice.syncAndWait(account)
        assertEquals("404", dav("GET", href).first)
        assertNull(DavDevice.event(resolver, cal, "Planning (final)"))
    }

    @Test
    fun tasksBothWaysInOpenTasks() {
        assumeTrue("OpenTasks is installed (the lane installs it)", OpenTasks.AUTHORITY in SystemAccount.authorities(ctx))
        val lists = DavDevice.taskLists(resolver, account)
        assertEquals("Personal and Tasks hold tasks", setOf(personal, "/remote.php/dav/calendars/demo/tasks/"), lists.keys)
        val passport = DavDevice.task(resolver, "Renew passport")
        assertNotNull(passport)
        assertNotNull(DavDevice.task(resolver, "Buy stamps"))

        // Done on the device, and a new task: both go up.
        resolver.update(ContentUris.withAppendedId(DavDevice.TASKS, passport!!), ContentValues().apply {
            put(OpenTasks.STATUS, OpenTasks.STATUS_COMPLETED)
            put(OpenTasks.COMPLETED, 1_796_000_000_000L)
        }, null, null)
        val bank = DavDevice.newTask(resolver, lists.getValue("/remote.php/dav/calendars/demo/tasks/"), "Call the bank")
        DavDevice.syncAndWait(account)
        val done = dav("GET", "/remote.php/dav/calendars/demo/tasks/passport.ics").second
        assertTrue(done, done.contains("STATUS:COMPLETED") && done.contains("PRIORITY:1"))
        val bankHref = DavDevice.taskSyncId(resolver, bank)
        assertNotNull(bankHref)
        assertTrue(dav("GET", bankHref!!).second.contains("SUMMARY:Call the bank"))

        // Changed on Hearth: comes down.
        val (etag, body) = dav("GET", "${personal}stamps.ics")
        dav("PUT", "${personal}stamps.ics", body.replace("SUMMARY:Buy stamps", "SUMMARY:Buy stamps and envelopes"), "If-Match" to etag)
        DavDevice.syncAndWait(account)
        assertNotNull(DavDevice.task(resolver, "Buy stamps and envelopes"))
    }

    @Test
    fun aRevokedAppPasswordIsAnAuthError() {
        runBlocking { core.davAccountRevoke(info.id) }
        assertTrue(!runBlocking { core.davAccountExists(info.id) })
        // The adapters' sync is told so (an auth error to Android) and
        // the device's contacts are left as they were.
        val refused = runCatching { DavSync(SystemAccount.config(ctx, account)).use { runBlocking { it.collections() } } }.exceptionOrNull()
        assertTrue("$refused", refused is CoreException.SignedOut)
        DavDevice.syncAndWait(account)
        assertNotNull(DavDevice.rawContact(resolver, account, "Ada Lovelace"))
    }

    /** A DAV request as another client (the web, another phone) makes it:
     *  answers the ETag (or the status for an error) and the body. */
    private fun dav(method: String, href: String, body: String = "", vararg headers: Pair<String, String>): Pair<String, String> {
        val c = URL("${Device.origin}$href").openConnection() as HttpURLConnection
        c.requestMethod = method
        val auth = Base64.encodeToString("${info.username}:${info.password}".toByteArray(), Base64.NO_WRAP)
        c.setRequestProperty("Authorization", "Basic $auth")
        for ((k, v) in headers) c.setRequestProperty(k, v)
        if (method == "PUT") {
            c.doOutput = true
            c.setRequestProperty("Content-Type", if (href.endsWith(".vcf")) "text/vcard" else "text/calendar")
            c.outputStream.use { it.write(body.toByteArray()) }
        }
        val code = c.responseCode
        if (code >= 400) return code.toString() to ""
        val text = c.inputStream.use { it.readBytes().toString(Charsets.UTF_8) }
        return (c.getHeaderField("ETag") ?: "") to text
    }
}
