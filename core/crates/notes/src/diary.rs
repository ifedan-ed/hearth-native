//! A diary's day names. A diary is a notebook with one page a day; the
//! page's file, and so its title, is the date as 2026-12-23, with any
//! words after it. The apps write the date out in the phone's language;
//! which day a title names is decided here once, as the web's splitDay.

/// A title that is a day: the day (`2026-12-23`) and the words after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayTitle<'a> {
    /// The day.
    pub day: &'a str,
    /// The words after the date, or empty.
    pub rest: &'a str,
}

/// The day a diary page's title begins with and the words after it, or
/// None when it is no day: `2026-02-30` is no date, and `2026-12-23rd` or
/// `2026-12-234` is another word.
pub fn split_day(title: &str) -> Option<DayTitle<'_>> {
    let day = title.get(..10)?;
    let shaped = day.bytes().enumerate().all(|(i, b)| if matches!(i, 4 | 7) { b == b'-' } else { b.is_ascii_digit() });
    if !shaped || !is_date(day) {
        return None;
    }
    let after = &title[10..];
    if after.starts_with(char::is_alphanumeric) {
        return None;
    }
    let rest = after.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | ':' | '–' | '-'));
    Some(DayTitle { day, rest })
}

/// Whether `2026-12-23` (its shape already checked) is a date of the
/// calendar.
fn is_date(day: &str) -> bool {
    let part = |r: std::ops::Range<usize>| day[r].parse::<u16>().unwrap_or(0);
    let month = u8::try_from(part(5..7)).ok().and_then(|m| time::Month::try_from(m).ok());
    let number = u8::try_from(part(8..10)).unwrap_or(0);
    month.is_some_and(|m| time::Date::from_calendar_date(i32::from(part(0..4)), m, number).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_names_its_day_as_on_the_web() {
        let of = |t| split_day(t).map(|d| (d.day, d.rest));
        assert_eq!(of("2026-12-23"), Some(("2026-12-23", "")));
        assert_eq!(of("2026-12-23 Trip to Oyo"), Some(("2026-12-23", "Trip to Oyo")));
        assert_eq!(of("2026-12-23 – Été"), Some(("2026-12-23", "Été")));
        assert_eq!(of("2028-02-29: leap"), Some(("2028-02-29", "leap")));
        for no in
            ["", "Ideas", "2026-02-30", "2026-13-01", "2026-12-23rd", "2026-12-234", "2026-12-2", "été 2026-12-23"]
        {
            assert_eq!(of(no), None, "{no:?}");
        }
    }
}
