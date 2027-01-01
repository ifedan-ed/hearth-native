//! A diary's days: the page of a day opened or made, the months and
//! pages its calendar shows, a diary's pages brought from Hearth, and the
//! time zone that says which day it is.
//!
//! Hearth makes a day's page by the day (`PUT .../days/{day}`), so two
//! devices asking for the same day get the same page. Offline the page is
//! made on the device, titled with the date; when it goes up it is asked
//! for by its day again (session.rs), never made as a new page.

use super::{Notes, row_from, row_new};
use crate::diary::split_day;
use crate::{Error, passing};
use hearth_core_api::{Client, Error as ApiError, types};
use hearth_core_store::{NoteListed, NoteMonth, NotePageRow};

/// The section Hearth makes in a new diary (Hearth's notes.DaysSection);
/// the device makes its placeholder alongside.
pub const DAYS_SECTION: &str = "Days";

/// The most months Hearth takes in one asking for a diary's days.
const MONTHS_MAX: usize = 400;

/// The store's setting that keeps the account's time zone for offline.
const ZONE: &str = "notes-time-zone";

impl Notes {
    /// The page of `day` (`2026-12-23`) in a diary's section: the one the
    /// device has, without the network; else Hearth's, made there when
    /// there is none. Hearth out of reach: a page on the device, where the
    /// person may write in the diary. Answers the page's id.
    pub async fn open_day(&self, api: &Client, section: i64, day: &str) -> Result<String, Error> {
        if split_day(day).is_none_or(|d| d.day != day) {
            return Err(Error::Internal(format!("{day:?} is no day")));
        }
        if !self.store.note_section_is_diary(section)? {
            return Err(Error::NotFound);
        }
        if let Some(id) = self.store.note_day_page(section, day)? {
            return Ok(id);
        }
        // A diary Hearth has not made yet has no days there to ask for.
        let refused = if section > 0 {
            match api.notes_day(section, day).await.map_err(Error::from) {
                Ok(d) => {
                    if self.store.note_page(&d.id)?.is_none() {
                        self.put_day(d.id.clone(), section, day)?;
                    }
                    return Ok(d.id);
                }
                Err(e) if passing(&e) => e,
                Err(e) => return Err(e),
            }
        } else {
            Error::Api(ApiError::Offline)
        };
        if !self.can_write(section)? {
            return Err(refused);
        }
        // The day pressed twice while Hearth was being asked: one page.
        if let Some(id) = self.store.note_day_page(section, day)? {
            return Ok(id);
        }
        let id = super::local_id(hearth_core_store::now_ms());
        self.put_day(id.clone(), section, day)?;
        Ok(id)
    }

    /// Lists a day's page that is new to the device. One already on
    /// Hearth gets its words when it opens.
    fn put_day(&self, id: String, section: i64, day: &str) -> Result<(), Error> {
        self.store.put_note_page(&NotePageRow {
            title: day.to_string(),
            day: day.to_string(),
            ..row_new(id, section)
        })?;
        self.sink.list_changed();
        Ok(())
    }

    /// Whether the person may write in a section's notebook.
    fn can_write(&self, section: i64) -> Result<bool, Error> {
        let (books, sections) = self.tree()?;
        Ok(sections.iter().any(|s| s.id == section && books.iter().any(|b| b.id == s.book && b.can_edit)))
    }

    /// A diary's months that have a page on the device, newest first.
    pub fn months(&self, section: i64) -> Result<Vec<NoteMonth>, Error> {
        Ok(self.store.note_months(section)?)
    }

    /// A month (`2026-12`) of a diary, newest day first, each day's page
    /// before its subpages.
    pub fn month_pages(&self, section: i64, month: &str) -> Result<Vec<NoteListed>, Error> {
        Ok(self.store.note_month_pages(section, month)?)
    }

    /// A diary's pages that are no day's.
    pub fn other_pages(&self, section: i64) -> Result<Vec<NoteListed>, Error> {
        Ok(self.store.note_other_pages(section)?)
    }

    /// The account's time zone as last heard from Hearth (`Africa/Lagos`),
    /// or empty when the account has none: the device's then counts.
    pub fn time_zone(&self) -> Result<String, Error> {
        Ok(self.store.setting(ZONE)?.unwrap_or_default())
    }

    /// Hearth's time zone of the account, kept for offline.
    pub(super) async fn load_time_zone(&self, api: &Client) -> Result<(), Error> {
        let zone = api.me_timezone().await?.time_zone;
        Ok(self.store.set_setting(ZONE, &zone)?)
    }

    /// A section's pages on Hearth, as the device keeps them. A diary is
    /// asked for its days, which alone say the day of a page whose title
    /// is a date written out.
    pub(super) async fn pages_from(&self, api: &Client, section: i64) -> Result<Vec<NotePageRow>, Error> {
        let pages = if self.store.note_section_is_diary(section)? {
            self.diary_from(api, section).await?
        } else {
            api.notes_pages(section).await?.pages
        };
        Ok(pages.iter().map(|p| row_from(p, section)).collect())
    }

    /// Every page of a diary. Hearth answers the pages of the months asked
    /// for and names every month: the device asks for those it knows, and
    /// again for any it did not.
    async fn diary_from(&self, api: &Client, section: i64) -> Result<Vec<types::NotePageInfo>, Error> {
        let mut ask: Vec<String> = self.store.note_months(section)?.into_iter().map(|m| m.month).collect();
        let mut asked: Vec<String> = Vec::new();
        let mut pages = Vec::new();
        loop {
            let now: Vec<String> = ask.drain(..ask.len().min(MONTHS_MAX)).collect();
            let months = now.join(",");
            let days = api.notes_days(section, (!now.is_empty()).then_some(months.as_str())).await?;
            pages.extend(days.pages);
            asked.extend(now);
            ask.extend(days.months.into_iter().map(|m| m.month));
            ask.retain(|m| !asked.contains(m));
            ask.sort_unstable();
            ask.dedup();
            if ask.is_empty() {
                pages.extend(days.others);
                return Ok(pages);
            }
        }
    }
}
