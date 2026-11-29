package com.danvics.hearth.accounts

import android.provider.ContactsContract.CommonDataKinds.Email
import android.provider.ContactsContract.CommonDataKinds.Event
import android.provider.ContactsContract.CommonDataKinds.Nickname
import android.provider.ContactsContract.CommonDataKinds.Note
import android.provider.ContactsContract.CommonDataKinds.Organization
import android.provider.ContactsContract.CommonDataKinds.Phone
import android.provider.ContactsContract.CommonDataKinds.StructuredName
import android.provider.ContactsContract.CommonDataKinds.StructuredPostal
import android.provider.ContactsContract.CommonDataKinds.Website
import com.danvics.hearth.core.DavAddress
import com.danvics.hearth.core.DavContact
import com.danvics.hearth.core.DavLabeled
import com.danvics.hearth.core.DavName

/**
 * One row of Android's contacts Data table as this app writes and reads
 * it: the MIME type and the columns by name (DATA1, DATA2...). Plain
 * values, not ContentValues, so the mapping is tested on the JVM.
 */
data class DataRow(val mime: String, val values: Map<String, String?>, val primary: Boolean = false)

/**
 * A contact and the system's Data rows, both ways ([rowsOf], [contactOf]).
 *
 * Reading the rows back is done field by field against what Hearth last
 * sent ([contactOf]'s base): a field whose rows are what the base would
 * give keeps the base's own value, so the kinds and forms Android has no
 * place for (TYPE=OTHER, a custom label's spelling, vCard 4's kinds) are
 * not rewritten by an edit of another field. The photo is not here: its
 * bytes go through the contacts provider's photo store (ContactsStore).
 */
object ContactRows {
    /** The columns read back per MIME type: those [rowsOf] writes, so the
     *  provider's own derived columns (a phone's normalised number, a
     *  name's phonetic parts) never look like an edit. */
    val COLUMNS: Map<String, List<String>> = mapOf(
        StructuredName.CONTENT_ITEM_TYPE to listOf(
            StructuredName.DISPLAY_NAME, StructuredName.FAMILY_NAME, StructuredName.GIVEN_NAME,
            StructuredName.MIDDLE_NAME, StructuredName.PREFIX, StructuredName.SUFFIX,
        ),
        Nickname.CONTENT_ITEM_TYPE to listOf(Nickname.NAME),
        Organization.CONTENT_ITEM_TYPE to listOf(Organization.COMPANY, Organization.DEPARTMENT, Organization.TITLE),
        Phone.CONTENT_ITEM_TYPE to listOf(Phone.NUMBER, Phone.TYPE, Phone.LABEL),
        Email.CONTENT_ITEM_TYPE to listOf(Email.ADDRESS, Email.TYPE, Email.LABEL),
        Website.CONTENT_ITEM_TYPE to listOf(Website.URL, Website.TYPE),
        StructuredPostal.CONTENT_ITEM_TYPE to listOf(
            StructuredPostal.POBOX, StructuredPostal.NEIGHBORHOOD, StructuredPostal.STREET, StructuredPostal.CITY,
            StructuredPostal.REGION, StructuredPostal.POSTCODE, StructuredPostal.COUNTRY, StructuredPostal.TYPE, StructuredPostal.LABEL,
        ),
        Event.CONTENT_ITEM_TYPE to listOf(Event.START_DATE, Event.TYPE),
        Note.CONTENT_ITEM_TYPE to listOf(Note.NOTE),
    )

    /** The MIME types this mapping owns: a rewrite replaces exactly these. */
    val MIMES: List<String> get() = COLUMNS.keys.toList()

    /** The rows of [c] (no photo). */
    fun rowsOf(c: DavContact): List<DataRow> = buildList {
        addAll(nameRows(c))
        if (c.nickname.isNotEmpty()) add(DataRow(Nickname.CONTENT_ITEM_TYPE, mapOf(Nickname.NAME to c.nickname)))
        addAll(orgRows(c))
        addAll(c.phones.map(::phoneRow))
        addAll(c.emails.map(::emailRow))
        addAll(c.urls.map { DataRow(Website.CONTENT_ITEM_TYPE, mapOf(Website.URL to it.value, Website.TYPE to Website.TYPE_OTHER.toString())) })
        addAll(c.addresses.map(::addressRow))
        addAll(birthdayRows(c))
        if (c.note.isNotEmpty()) add(DataRow(Note.CONTENT_ITEM_TYPE, mapOf(Note.NOTE to c.note)))
    }

    /**
     * The contact in [rows], made from [base] (what Hearth last sent; null
     * for a contact made on the device): each field the rows leave as the
     * base had it keeps the base's value. [photo] is the photo now on the
     * device.
     */
    fun contactOf(rows: List<DataRow>, base: DavContact?, photo: ByteArray): DavContact {
        val b = base ?: empty()
        fun same(pick: (DavContact) -> List<DataRow>, mimes: Set<String>) =
            normal(pick(b)) == normal(rows.filter { it.mime in mimes })
        val name = rows.firstOrNull { it.mime == StructuredName.CONTENT_ITEM_TYPE }?.values.orEmpty()
        val org = rows.firstOrNull { it.mime == Organization.CONTENT_ITEM_TYPE }?.values.orEmpty()
        val sameName = same(::nameRows, setOf(StructuredName.CONTENT_ITEM_TYPE))
        val sameOrg = same(::orgRows, setOf(Organization.CONTENT_ITEM_TYPE))
        return b.copy(
            formattedName = if (sameName) b.formattedName else name[StructuredName.DISPLAY_NAME].orEmpty(),
            name = if (sameName) b.name else DavName(
                family = name[StructuredName.FAMILY_NAME].orEmpty(),
                given = name[StructuredName.GIVEN_NAME].orEmpty(),
                additional = name[StructuredName.MIDDLE_NAME].orEmpty(),
                prefix = name[StructuredName.PREFIX].orEmpty(),
                suffix = name[StructuredName.SUFFIX].orEmpty(),
            ),
            nickname = rows.firstOrNull { it.mime == Nickname.CONTENT_ITEM_TYPE }?.values?.get(Nickname.NAME).orEmpty(),
            organization = if (sameOrg) b.organization else org[Organization.COMPANY].orEmpty(),
            department = if (sameOrg) b.department else org[Organization.DEPARTMENT].orEmpty(),
            title = if (sameOrg) b.title else org[Organization.TITLE].orEmpty(),
            phones = if (same({ it.phones.map(::phoneRow) }, setOf(Phone.CONTENT_ITEM_TYPE))) b.phones
            else rows.filter { it.mime == Phone.CONTENT_ITEM_TYPE }.map(::phoneOf),
            emails = if (same({ it.emails.map(::emailRow) }, setOf(Email.CONTENT_ITEM_TYPE))) b.emails
            else rows.filter { it.mime == Email.CONTENT_ITEM_TYPE }.map(::emailOf),
            urls = if (same({ c -> c.urls.map { DataRow(Website.CONTENT_ITEM_TYPE, mapOf(Website.URL to it.value, Website.TYPE to Website.TYPE_OTHER.toString())) } }, setOf(Website.CONTENT_ITEM_TYPE))) b.urls
            else rows.filter { it.mime == Website.CONTENT_ITEM_TYPE }.map { DavLabeled(emptyList(), "", it.values[Website.URL].orEmpty(), false) },
            addresses = if (same({ it.addresses.map(::addressRow) }, setOf(StructuredPostal.CONTENT_ITEM_TYPE))) b.addresses
            else rows.filter { it.mime == StructuredPostal.CONTENT_ITEM_TYPE }.map(::addressOf),
            birthday = if (same(::birthdayRows, setOf(Event.CONTENT_ITEM_TYPE))) b.birthday
            else rows.firstOrNull { it.mime == Event.CONTENT_ITEM_TYPE && it.values[Event.TYPE] == Event.TYPE_BIRTHDAY.toString() }
                ?.values?.get(Event.START_DATE).orEmpty(),
            note = rows.firstOrNull { it.mime == Note.CONTENT_ITEM_TYPE }?.values?.get(Note.NOTE).orEmpty(),
            photo = photo,
        )
    }

    /** A contact with nothing in it: the base of one made on the device. */
    fun empty() = DavContact(
        uid = "", formattedName = "", name = DavName("", "", "", "", ""), nickname = "", organization = "",
        department = "", title = "", phones = emptyList(), emails = emptyList(), urls = emptyList(),
        addresses = emptyList(), birthday = "", note = "", photo = ByteArray(0), categories = emptyList(),
    )

    /** Rows compared as the provider gives them back: empty values and
     *  nulls alike, the order kept (it is the person's order). */
    private fun normal(rows: List<DataRow>) =
        rows.map { r -> r.mime to r.values.filterValues { !it.isNullOrEmpty() } + ("primary" to r.primary.toString()) }

    private fun nameRows(c: DavContact): List<DataRow> {
        val n = c.name
        if (c.formattedName.isEmpty() && listOf(n.family, n.given, n.additional, n.prefix, n.suffix).all { it.isEmpty() }) return emptyList()
        return listOf(
            DataRow(
                StructuredName.CONTENT_ITEM_TYPE,
                mapOf(
                    StructuredName.DISPLAY_NAME to c.formattedName, StructuredName.FAMILY_NAME to n.family,
                    StructuredName.GIVEN_NAME to n.given, StructuredName.MIDDLE_NAME to n.additional,
                    StructuredName.PREFIX to n.prefix, StructuredName.SUFFIX to n.suffix,
                ),
            ),
        )
    }

    private fun orgRows(c: DavContact): List<DataRow> =
        if (c.organization.isEmpty() && c.department.isEmpty() && c.title.isEmpty()) emptyList()
        else listOf(
            DataRow(
                Organization.CONTENT_ITEM_TYPE,
                mapOf(Organization.COMPANY to c.organization, Organization.DEPARTMENT to c.department, Organization.TITLE to c.title),
            ),
        )

    private fun birthdayRows(c: DavContact): List<DataRow> =
        if (c.birthday.isEmpty()) emptyList()
        else listOf(DataRow(Event.CONTENT_ITEM_TYPE, mapOf(Event.START_DATE to c.birthday, Event.TYPE to Event.TYPE_BIRTHDAY.toString())))

    /** A kind's custom label, or the Android type for the vCard kinds. */
    private fun labelled(l: DavLabeled, type: Int, custom: Int, typeCol: String, labelCol: String): Map<String, String?> =
        if (l.label.isNotEmpty()) mapOf(typeCol to custom.toString(), labelCol to l.label) else mapOf(typeCol to type.toString())

    private fun phoneRow(l: DavLabeled): DataRow {
        val t = l.types.toSet()
        val type = when {
            "cell" in t -> Phone.TYPE_MOBILE
            "fax" in t && "work" in t -> Phone.TYPE_FAX_WORK
            "fax" in t && "home" in t -> Phone.TYPE_FAX_HOME
            "fax" in t -> Phone.TYPE_OTHER_FAX
            "pager" in t -> Phone.TYPE_PAGER
            "main" in t -> Phone.TYPE_MAIN
            "work" in t -> Phone.TYPE_WORK
            "home" in t -> Phone.TYPE_HOME
            else -> Phone.TYPE_OTHER
        }
        return DataRow(Phone.CONTENT_ITEM_TYPE, mapOf(Phone.NUMBER to l.value) + labelled(l, type, Phone.TYPE_CUSTOM, Phone.TYPE, Phone.LABEL), l.preferred)
    }

    private fun phoneOf(r: DataRow): DavLabeled {
        val types = when (r.values[Phone.TYPE]?.toIntOrNull()) {
            Phone.TYPE_MOBILE -> listOf("cell")
            Phone.TYPE_HOME -> listOf("home")
            Phone.TYPE_WORK -> listOf("work")
            Phone.TYPE_FAX_WORK -> listOf("work", "fax")
            Phone.TYPE_FAX_HOME -> listOf("home", "fax")
            Phone.TYPE_OTHER_FAX -> listOf("fax")
            Phone.TYPE_PAGER -> listOf("pager")
            Phone.TYPE_MAIN -> listOf("main")
            else -> emptyList()
        }
        val label = if (r.values[Phone.TYPE] == Phone.TYPE_CUSTOM.toString()) r.values[Phone.LABEL].orEmpty() else ""
        return DavLabeled(types, label, r.values[Phone.NUMBER].orEmpty(), r.primary)
    }

    private fun emailRow(l: DavLabeled): DataRow {
        val t = l.types.toSet()
        val type = when {
            "home" in t -> Email.TYPE_HOME
            "work" in t -> Email.TYPE_WORK
            "cell" in t -> Email.TYPE_MOBILE
            else -> Email.TYPE_OTHER
        }
        return DataRow(Email.CONTENT_ITEM_TYPE, mapOf(Email.ADDRESS to l.value) + labelled(l, type, Email.TYPE_CUSTOM, Email.TYPE, Email.LABEL), l.preferred)
    }

    private fun emailOf(r: DataRow): DavLabeled {
        val types = when (r.values[Email.TYPE]?.toIntOrNull()) {
            Email.TYPE_HOME -> listOf("home")
            Email.TYPE_WORK -> listOf("work")
            Email.TYPE_MOBILE -> listOf("cell")
            else -> emptyList()
        }
        val label = if (r.values[Email.TYPE] == Email.TYPE_CUSTOM.toString()) r.values[Email.LABEL].orEmpty() else ""
        return DavLabeled(types, label, r.values[Email.ADDRESS].orEmpty(), r.primary)
    }

    private fun addressRow(a: DavAddress): DataRow {
        val t = a.types.toSet()
        val type = when {
            "home" in t -> StructuredPostal.TYPE_HOME
            "work" in t -> StructuredPostal.TYPE_WORK
            else -> StructuredPostal.TYPE_OTHER
        }
        val values = mapOf(
            StructuredPostal.POBOX to a.poBox, StructuredPostal.NEIGHBORHOOD to a.extended,
            StructuredPostal.STREET to a.street, StructuredPostal.CITY to a.city, StructuredPostal.REGION to a.region,
            StructuredPostal.POSTCODE to a.postcode, StructuredPostal.COUNTRY to a.country,
        ) + if (a.label.isNotEmpty()) mapOf(StructuredPostal.TYPE to StructuredPostal.TYPE_CUSTOM.toString(), StructuredPostal.LABEL to a.label)
        else mapOf(StructuredPostal.TYPE to type.toString())
        return DataRow(StructuredPostal.CONTENT_ITEM_TYPE, values)
    }

    private fun addressOf(r: DataRow): DavAddress {
        val v = r.values
        val types = when (v[StructuredPostal.TYPE]?.toIntOrNull()) {
            StructuredPostal.TYPE_HOME -> listOf("home")
            StructuredPostal.TYPE_WORK -> listOf("work")
            else -> emptyList()
        }
        val label = if (v[StructuredPostal.TYPE] == StructuredPostal.TYPE_CUSTOM.toString()) v[StructuredPostal.LABEL].orEmpty() else ""
        return DavAddress(
            types = types, label = label, poBox = v[StructuredPostal.POBOX].orEmpty(),
            extended = v[StructuredPostal.NEIGHBORHOOD].orEmpty(), street = v[StructuredPostal.STREET].orEmpty(),
            city = v[StructuredPostal.CITY].orEmpty(), region = v[StructuredPostal.REGION].orEmpty(),
            postcode = v[StructuredPostal.POSTCODE].orEmpty(), country = v[StructuredPostal.COUNTRY].orEmpty(),
        )
    }
}
