package com.danvics.hearth.notes

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.NoteMonth
import com.danvics.hearth.core.NoteRow
import java.time.LocalDate
import java.time.YearMonth

/**
 * The diary on screen: its months from the device, the pages of those
 * unfolded, the pages that are no day's, and the month its calendar
 * shows. [NotesModel] reads it again with the lists ([read]) and opens
 * its days.
 */
class DiaryModel(private val core: HearthInterface, private val clock: NotesModel.Clock) {
    /** The diary's section. */
    var section by mutableLongStateOf(0L)
        private set

    /** The person may write in it: days without a page can be made. */
    var canEdit by mutableStateOf(false)
        private set

    /** Today in the account's time zone. */
    var today: LocalDate by mutableStateOf(LocalDate.ofEpochDay(0))
        private set

    /** The months that have pages, newest first. */
    var months by mutableStateOf<List<NoteMonth>>(emptyList())
        private set

    /** The unfolded months' pages, by month (`2026-12`). */
    var pages by mutableStateOf<Map<String, List<NoteRow>>>(emptyMap())
        private set

    /** The pages that are no day's. */
    var others by mutableStateOf<List<NoteRow>>(emptyList())
        private set

    /** The unfolded years. */
    var years by mutableStateOf<Set<Int>>(emptySet())
        private set

    /** The month the calendar shows. */
    var shown: YearMonth by mutableStateOf(YearMonth.from(LocalDate.ofEpochDay(0)))
        private set

    /** The person has folded or unfolded a month: the list stays as they
     *  left it when pages arrive. */
    private var touched = false

    /** Reads diary [of]. One not shown before starts at today, with this
     *  month unfolded, or the newest that has pages. */
    fun read(of: Long, canEdit: Boolean) {
        today = todayNow()
        val here = YearMonth.from(today)
        if (of != section) {
            shown = here
            years = emptySet()
            pages = emptyMap()
            touched = false
        }
        section = of
        this.canEdit = canEdit
        months = core.notesMonths(of)
        val open = if (touched) pages.keys else setOfNotNull((months.firstOrNull { it.month == here.toString() } ?: months.firstOrNull())?.month)
        if (!touched) years = open.map { YearMonth.parse(it).year }.filter { it != today.year }.toSet()
        pages = open.filter { m -> months.any { it.month == m } }.associateWith(::pagesOf)
        others = clock.now().let { core.notesOtherPages(of, it, clock.offsetMinutes(it)) }
    }

    /** The section took Hearth's id: the same diary, as it is shown. */
    fun follow(from: Long, to: Long) {
        if (section == from) section = to
    }

    /** Today, asked of the clock now. */
    fun todayNow(): LocalDate = DiaryDays.today(zone(), clock.now())

    /** How long until [today] is yesterday. */
    fun msToTomorrow(): Long = DiaryDays.msToTomorrow(zone(), clock.now())

    private fun zone() = DiaryDays.zone(core.notesTimeZone())

    /** Folds or unfolds [month]. */
    fun toggle(month: String) {
        touched = true
        pages = if (month in pages) pages - month else pages + (month to pagesOf(month))
    }

    /** Folds or unfolds [year]. */
    fun toggle(year: Int) {
        touched = true
        years = if (year in years) years - year else years + year
    }

    /** Turns the calendar by [months]. */
    fun turn(months: Long) {
        shown = shown.plusMonths(months)
    }

    /** The calendar shows [day]'s month. */
    fun turnTo(day: LocalDate) {
        shown = YearMonth.from(day)
    }

    /** The days of [month] that have a page. */
    fun written(month: YearMonth): Set<Int> =
        months.firstOrNull { it.month == month.toString() }?.days.orEmpty().map { it.toInt() }.toSet()

    private fun pagesOf(month: String): List<NoteRow> =
        clock.now().let { core.notesMonthPages(section, month, it, clock.offsetMinutes(it)) }
}
