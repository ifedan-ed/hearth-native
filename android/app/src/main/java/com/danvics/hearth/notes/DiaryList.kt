package com.danvics.hearth.notes

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.NoteMonth
import com.danvics.hearth.core.NoteRow
import com.danvics.hearth.ui.hearthColours
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.TextStyle

/*
 * A diary in Notes' list, as the web lays it out: a month's calendar, the
 * days written so far folded by month and year, then the pages that are no
 * day's.
 */

/** The diary's part of the list. [selected] is the open note, [rows]
 *  draws a card of pages. */
fun LazyListScope.diary(model: NotesModel, selected: String?, rows: LazyListScope.(List<NoteRow>) -> Unit) {
    val diary = model.diary
    item(key = "calendar", contentType = "calendar") {
        val open = (diary.pages.values.flatten().firstOrNull { it.id == selected })?.day?.date?.let(LocalDate::parse)
        MonthCalendar(diary, open, onDay = model::openDay)
    }
    for (fold in DiaryDays.folds(diary.months, diary.today.year)) {
        when (fold) {
            is DiaryDays.Fold.Month -> month(diary, fold.month, rows)
            is DiaryDays.Fold.Year -> {
                val open = fold.year in diary.years
                item(key = "year:${fold.year}", contentType = "head") {
                    FoldHead(fold.year.toString(), fold.months.sumOf { it.days.size }, open, "year:${fold.year}") { diary.toggle(fold.year) }
                }
                if (open) for (m in fold.months) month(diary, m, rows)
            }
        }
    }
    if (diary.others.isNotEmpty()) {
        item(key = "others", contentType = "head") {
            Text(
                stringResource(R.string.other_pages), style = MaterialTheme.typography.headlineSmall,
                modifier = Modifier.padding(start = 4.dp, top = 20.dp, bottom = 8.dp).testTag("diary-others"),
            )
        }
        rows(diary.others)
    }
}

/** A month: its heading, and its pages when unfolded. */
private fun LazyListScope.month(diary: DiaryModel, month: NoteMonth, rows: LazyListScope.(List<NoteRow>) -> Unit) {
    val pages = diary.pages[month.month]
    item(key = "month:${month.month}", contentType = "head") {
        FoldHead(DiaryDays.monthName(YearMonth.parse(month.month)), month.days.size, pages != null, "month:${month.month}") { diary.toggle(month.month) }
    }
    if (pages != null) rows(pages)
}

/** A fold's heading: its name, how many days it holds, and which way it
 *  folds. */
@Composable
private fun FoldHead(name: String, days: Int, open: Boolean, tag: String, onClick: () -> Unit) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val state = stringResource(if (open) R.string.unfolded else R.string.folded)
    Row(
        Modifier.fillMaxWidth().padding(top = 12.dp).heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp))
            .clickable(role = Role.Button, onClick = onClick).semantics { stateDescription = state }.padding(horizontal = 4.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(name, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.weight(1f))
        Text(days.toString(), style = MaterialTheme.typography.bodyLarge, color = muted)
        Spacer(Modifier.width(8.dp))
        Icon(painterResource(if (open) R.drawable.ic_chevron_up else R.drawable.ic_chevron_down), null, Modifier.size(20.dp), tint = muted)
    }
}

/** A month's days: today ringed, the open page's day filled, a mark under
 *  each day that has a page. In a diary one may only read, the days
 *  without a page do nothing. */
@Composable
private fun MonthCalendar(diary: DiaryModel, open: LocalDate?, onDay: (LocalDate) -> Unit) {
    val locale = LocalLocale.current.platformLocale
    val weekdays = DiaryDays.weekdays(locale)
    val month = diary.shown
    val written = diary.written(month)
    // Another page's day opened: the calendar turns to it.
    LaunchedEffect(open) { if (open != null) diary.turnTo(open) }
    Column(Modifier.fillMaxWidth().padding(top = 8.dp).clip(RoundedCornerShape(20.dp)).background(hearthColours.fill).padding(8.dp).testTag("diary-calendar")) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                DiaryDays.monthName(month, locale), style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(start = 12.dp).testTag("diary-month"),
            )
            BarIcon(R.drawable.ic_chevron_left, stringResource(R.string.previous_month), "diary-previous") { diary.turn(-1) }
            BarIcon(R.drawable.ic_chevron_right, stringResource(R.string.next_month), "diary-next") { diary.turn(1) }
        }
        Row {
            for (d in weekdays) {
                Text(
                    d.getDisplayName(TextStyle.NARROW_STANDALONE, locale), textAlign = TextAlign.Center, maxLines = 1,
                    style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.weight(1f).semantics { contentDescription = d.getDisplayName(TextStyle.FULL_STANDALONE, locale) },
                )
            }
        }
        for (week in DiaryDays.weeks(month, weekdays.first())) {
            Row {
                for (day in week) {
                    Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                        if (day != null) {
                            val has = day.dayOfMonth in written
                            DayCell(day, has, day == diary.today, day == open, enabled = has || diary.canEdit) { onDay(day) }
                        }
                    }
                }
            }
        }
    }
}

/** One day of the calendar. */
@Composable
private fun DayCell(day: LocalDate, written: Boolean, today: Boolean, open: Boolean, enabled: Boolean, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val ink = when {
        open -> scheme.onPrimary
        !enabled -> scheme.onSurface.copy(alpha = 0.38f)
        today -> scheme.primary
        else -> scheme.onSurface
    }
    val label = DiaryDays.written(day)
    val has = stringResource(R.string.has_page)
    Column(
        Modifier
            .padding(1.dp).fillMaxWidth().heightIn(min = 44.dp)
            .clip(CircleShape)
            .background(if (open) scheme.primary else Color.Transparent)
            .then(if (today) Modifier.border(1.5.dp, scheme.primary, CircleShape) else Modifier)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics(mergeDescendants = true) {
                contentDescription = label
                selected = open
                if (written) stateDescription = has
            }
            .padding(vertical = 4.dp)
            .testTag("day:$day"),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = androidx.compose.foundation.layout.Arrangement.Center,
    ) {
        Text(day.dayOfMonth.toString(), style = MaterialTheme.typography.bodyMedium, color = ink, maxLines = 1, softWrap = false)
        // Kept on days without a page too, so the numbers stay in line.
        Box(Modifier.size(5.dp).background(if (!written) Color.Transparent else if (open) scheme.onPrimary else scheme.primary, CircleShape))
    }
}
