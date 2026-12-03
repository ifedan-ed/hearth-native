package com.danvics.hearth.talk.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Day
import com.danvics.hearth.talk.model.When
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import java.util.Locale

/** The locale the screen is drawn in (observed: a change redraws). */
@Composable
private fun locale(): Locale = androidx.compose.ui.platform.LocalConfiguration.current.locales[0]

/** The phone's own clock format (24-hour or not), as the status bar's. */
@Composable
fun clockText(t: LocalTime): String {
    val context = androidx.compose.ui.platform.LocalContext.current
    val pattern = if (android.text.format.DateFormat.is24HourFormat(context)) "HH:mm" else "h:mm a"
    return t.format(DateTimeFormatter.ofPattern(pattern, locale()))
}

/** A row's time in words (Times.row). */
@Composable
fun whenText(w: When): String = when (w) {
    is When.Time -> clockText(w.time)
    When.Yesterday -> stringResource(R.string.yesterday)
    is When.Weekday -> w.day.getDisplayName(TextStyle.FULL, locale())
    is When.Date -> w.date.format(DateTimeFormatter.ofPattern(if (w.withYear) "dd/MM/yy" else "dd/MM", locale()))
}

/** A day separator's words (Times.day). */
@Composable
fun dayText(d: Day): String = when (d) {
    Day.Today -> stringResource(R.string.today)
    Day.Yesterday -> stringResource(R.string.yesterday)
    is Day.Weekday -> d.day.getDisplayName(TextStyle.FULL, locale())
    is Day.Date -> d.date.format(if (d.withYear) DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG).withLocale(locale()) else DateTimeFormatter.ofPattern("d MMMM", locale()))
}
