package com.danvics.hearth.accounts

import android.provider.ContactsContract.CommonDataKinds.Phone
import android.provider.ContactsContract.CommonDataKinds.StructuredName
import com.danvics.hearth.core.DavAddress
import com.danvics.hearth.core.DavLabeled
import com.danvics.hearth.core.DavName
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

/** A contact to the contacts provider's rows and back. */
class ContactRowsTest {
    private val ada = ContactRows.empty().copy(
        uid = "ada",
        formattedName = "Ada Lovelace",
        name = DavName("Lovelace", "Ada", "", "", ""),
        organization = "Analytical Engines",
        phones = listOf(
            DavLabeled(listOf("cell"), "", "+44 20 7946 0000", true),
            // A kind Android has no type for: kept as Hearth wrote it.
            DavLabeled(listOf("voice", "x-satellite"), "", "+881 0000", false),
        ),
        emails = listOf(DavLabeled(emptyList(), "Royal Society", "ada@example.org", false)),
        addresses = listOf(DavAddress(listOf("home"), "", "", "", "12 St James's Square", "London", "", "SW1Y 4JH", "United Kingdom")),
        birthday = "1815-12-10",
        categories = listOf("Family"),
        photo = byteArrayOf(1, 2, 3),
    )

    @Test
    fun rowsReadBackUnchangedKeepEveryFieldAsHearthSentIt() {
        val back = ContactRows.contactOf(ContactRows.rowsOf(ada), ada, ada.photo)
        // ByteArray compares by reference in a data class: the photo apart.
        val none = ByteArray(0)
        assertEquals(ada.copy(photo = none), back.copy(photo = none))
        assertArrayEquals(ada.photo, back.photo)
        assertEquals(listOf("Family"), back.categories)
    }

    @Test
    fun anEditOfOneFieldChangesOnlyThatField() {
        val rows = ContactRows.rowsOf(ada).map { r ->
            if (r.mime == Phone.CONTENT_ITEM_TYPE && r.values[Phone.NUMBER] == "+44 20 7946 0000") {
                r.copy(values = r.values + (Phone.NUMBER to "+44 20 7946 0001"))
            } else r
        }
        val back = ContactRows.contactOf(rows, ada, ada.photo)
        assertEquals("+44 20 7946 0001", back.phones[0].value)
        assertEquals(listOf("cell"), back.phones[0].types)
        assertEquals(ada.addresses, back.addresses)
        assertEquals(ada.emails, back.emails)
    }

    @Test
    fun aContactMadeOnTheDeviceReadsItsRows() {
        val rows = listOf(
            DataRow(StructuredName.CONTENT_ITEM_TYPE, mapOf(StructuredName.DISPLAY_NAME to "Grace Hopper", StructuredName.GIVEN_NAME to "Grace", StructuredName.FAMILY_NAME to "Hopper")),
            DataRow(Phone.CONTENT_ITEM_TYPE, mapOf(Phone.NUMBER to "+1 555 0100", Phone.TYPE to Phone.TYPE_WORK.toString())),
            DataRow(Phone.CONTENT_ITEM_TYPE, mapOf(Phone.NUMBER to "+1 555 0101", Phone.TYPE to Phone.TYPE_CUSTOM.toString(), Phone.LABEL to "Lab")),
        )
        val c = ContactRows.contactOf(rows, null, ByteArray(0))
        assertEquals("Grace Hopper", c.formattedName)
        assertEquals("Hopper", c.name.family)
        assertEquals(listOf(DavLabeled(listOf("work"), "", "+1 555 0100", false), DavLabeled(emptyList(), "Lab", "+1 555 0101", false)), c.phones)
        assertEquals("", c.uid)
    }
}
