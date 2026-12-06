//! A file opened in the reader: Hearth's reader state for it (kept on the
//! device for its version), its chapters' text, and the place one is at,
//! saved on the device at once and sent to Hearth when it answers.

use crate::Error;
use crate::library::Reader;
use crate::place::{self, EpubPlace, PdfPlace, Place};
use crate::text::ChapterText;
use hearth_core_api::{Client, Error as ApiError, types};
use hearth_core_store::{ReaderItem, ReaderPlace, now_ms};

/// A file opened: Hearth's answer and the place to open it at.
#[derive(Debug, Clone)]
pub struct Book {
    /// Hearth's reader state (where one was, highlights, contents).
    pub opened: types::Opened,
    /// Where to open: the device's place when Hearth has not got it yet,
    /// else Hearth's.
    pub place: Option<Place>,
    /// How far through that place is, 0 to 100.
    pub percent: f64,
}

impl Book {
    /// The file's id.
    pub fn file_id(&self) -> i64 {
        self.opened.file.id
    }

    /// The file's version (chapters' text is kept per version).
    pub fn etag(&self) -> &str {
        &self.opened.file.etag
    }

    /// Whether it is an EPUB (else a PDF).
    pub fn is_epub(&self) -> bool {
        self.opened.kind == "epub"
    }

    /// The chapters in Hearth's reading order.
    pub fn chapters(&self) -> &[types::Chapter] {
        self.opened.chapters.as_deref().unwrap_or_default()
    }

    /// The chapters' sizes, for how far through a place is.
    pub fn weights(&self) -> Vec<i64> {
        self.chapters().iter().map(|c| c.weight).collect()
    }

    /// A chapter's place among the book's linear chapters: the index of
    /// its page in an EPUB reader's reading order (Readium's, which lists
    /// the linear spine items, as Hearth's chapters list every spine
    /// item in order with whether it is linear). None: not linear.
    pub fn reading_index(&self, chapter: i64) -> Option<u32> {
        let c = self.chapters().get(usize::try_from(chapter).ok()?)?;
        c.linear.then(|| self.chapters()[..chapter as usize].iter().filter(|c| c.linear).count() as u32)
    }

    /// The chapter of a page of the reading order (the inverse of
    /// [`Book::reading_index`]).
    pub fn chapter_of(&self, reading_index: u32) -> Option<i64> {
        self.chapters().iter().enumerate().filter(|(_, c)| c.linear).nth(reading_index as usize).map(|(i, _)| i as i64)
    }

    /// The linear chapter after `chapter`, if any (read aloud goes on to it).
    pub fn next_linear(&self, chapter: i64) -> Option<i64> {
        let from = usize::try_from(chapter + 1).ok()?;
        self.chapters().iter().enumerate().skip(from).find(|(_, c)| c.linear).map(|(i, _)| i as i64)
    }

    /// How far through the book a place is.
    pub fn percent_of(&self, p: &Place, pages: i64) -> f64 {
        match p {
            Place::Epub(e) => place::epub_percent(&self.weights(), e),
            Place::Pdf(d) => place::pdf_percent(pages, d),
        }
    }

    /// The book with the device's place when that is newer than Hearth's.
    fn with_place(opened: types::Opened, kept: Option<ReaderPlace>) -> Book {
        let hearth = (Place::from_json(&opened.progress.position), opened.progress.percent);
        let (place, percent) = match kept
            .and_then(|k| Place::from_json(&serde_json::from_str(&k.position).ok()?).map(|p| (p, k.percent)))
        {
            Some((p, percent)) => (Some(p), percent),
            None => hearth,
        };
        Book { opened, place, percent }
    }
}

impl Reader {
    /// A file as last opened on this device, without asking Hearth (the
    /// reader's first frame). None: never opened here.
    pub fn book_kept(&self, file_id: i64) -> Result<Option<Book>, Error> {
        let Some((_, json)) = self.store.reader_book(file_id)? else { return Ok(None) };
        let Ok(opened) = serde_json::from_str::<types::Opened>(&json) else { return Ok(None) };
        Ok(Some(Book::with_place(opened, self.pending_place(file_id)?)))
    }

    /// Opens a file in the reader on Hearth (which puts it in the
    /// Library) and keeps the answer. Offline, the kept one.
    pub async fn open(&self, api: &Client, file_id: i64) -> Result<Book, Error> {
        // A place saved offline goes first, so Hearth answers with it.
        self.send_places(api).await.or_else(offline_ok)?;
        let opened = match api.reader_open(file_id).await {
            Ok(o) => o,
            Err(ApiError::Offline) => return self.book_kept(file_id)?.ok_or(Error::NotKept),
            Err(e) => return Err(e.into()),
        };
        let json = serde_json::to_string(&opened).map_err(|e| ApiError::Decode(e.to_string()))?;
        self.store.reader_put_book(file_id, &opened.file.etag, &json)?;
        if self.store.reader_item(file_id)?.is_none() {
            self.put_on_shelf(&opened)?;
        }
        Ok(Book::with_place(opened, self.pending_place(file_id)?))
    }

    /// A file opened for the first time here: on the shelf at once, as
    /// Hearth's next Library answer will have it.
    fn put_on_shelf(&self, o: &types::Opened) -> Result<(), Error> {
        let now = now_ms();
        let it = ReaderItem {
            file_id: o.file.id,
            path: o.file.path.clone(),
            name: o.file.name.clone(),
            etag: o.file.etag.clone(),
            mime: o.file.mime.clone(),
            size: o.file.size,
            kind: o.kind.clone(),
            title: o.title.clone(),
            author: o.author.clone().unwrap_or_default(),
            percent: o.progress.percent,
            opened_at: now,
            read_at: 0,
            marks: o.marks.len() as i64,
            shelves: Vec::new(),
        };
        self.store.reader_put_item(&it)?;
        let mut rows = self.store.list_page(crate::library::FILES_LIST, None, 0, u64::MAX)?;
        rows.insert(0, crate::library::list_row(&it));
        self.store.replace_list(crate::library::FILES_LIST, &rows)?;
        Ok(())
    }

    /// A chapter's text kept on the device, when it is.
    pub fn chapter_kept(&self, book: &Book, chapter: i64) -> Result<Option<ChapterText>, Error> {
        Ok(self.store.reader_chapter(book.file_id(), chapter, book.etag())?.map(|t| ChapterText::from_text(&t)))
    }

    /// A chapter's text: kept, or read from Hearth and kept.
    pub async fn chapter(&self, api: &Client, book: &Book, chapter: i64) -> Result<ChapterText, Error> {
        if let Some(t) = self.chapter_kept(book, chapter)? {
            return Ok(t);
        }
        let html = api.reader_chapter(book.file_id(), chapter).await?.html;
        let text = ChapterText::from_html(&html);
        self.store.reader_put_chapter(book.file_id(), chapter, book.etag(), &text.text())?;
        Ok(text)
    }

    /// Fetches every chapter not kept yet (a book kept offline reads
    /// aloud and keeps its places with no network). Answers how many
    /// chapters are kept.
    pub async fn keep_chapters(&self, api: &Client, book: &Book) -> Result<usize, Error> {
        for i in 0..book.chapters().len() as i64 {
            self.chapter(api, book, i).await?;
        }
        Ok(book.chapters().len())
    }

    /// Saves where one is in an EPUB: on the device now (the shelf shows
    /// it at once), for Hearth with the next [`Reader::send_places`].
    /// `words` are the first words shown (Readium's text of the first
    /// element on screen): with the chapter's text kept, they give the
    /// offset that finds the place again at any text size. Answers how
    /// far through the book it is.
    pub fn save_epub_place(&self, book: &Book, chapter: i64, at: f64, words: Option<&str>) -> Result<f64, Error> {
        let at = at.clamp(0.0, 1.0);
        let offset = match (words, self.chapter_kept(book, chapter)?) {
            (Some(w), Some(text)) => text.locate("", w, (at * text.len() as f64) as usize).map(|o| o as i64),
            _ => None,
        };
        let p = Place::Epub(EpubPlace { chapter, at, offset });
        self.save_place(book, &p, 0)
    }

    /// Saves where one is in a PDF of `pages` pages.
    pub fn save_pdf_place(&self, book: &Book, page: i64, at: f64, pages: i64) -> Result<f64, Error> {
        let p = Place::Pdf(PdfPlace { page: page.max(1), at: at.clamp(0.0, 1.0) });
        self.save_place(book, &p, pages)
    }

    fn save_place(&self, book: &Book, p: &Place, pages: i64) -> Result<f64, Error> {
        let percent = book.percent_of(p, pages);
        let at = now_ms();
        let position = p.to_json().to_string();
        // The same place twice is not sent twice (the web's rule).
        if self.store.reader_place(book.file_id())?.is_some_and(|k| k.position == position) {
            return Ok(percent);
        }
        let row = ReaderPlace { file_id: book.file_id(), position, percent, title: String::new(), at };
        self.store.reader_put_place(&row, true)?;
        self.store.reader_item_read(book.file_id(), percent, at)?;
        Ok(percent)
    }

    /// Sends the places Hearth has not got. Offline, they wait.
    pub async fn send_places(&self, api: &Client) -> Result<(), Error> {
        for p in self.store.reader_places_pending()? {
            let position = position_of(&p);
            let title = (!p.title.is_empty()).then(|| p.title.clone());
            let body = types::SaveProgress { percent: p.percent.clamp(0.0, 100.0), position, title };
            match api.reader_progress(p.file_id, &body).await {
                Ok(_) => {
                    self.store.reader_place_sent(p.file_id, p.at)?;
                    self.keep_sent_place(&p)?;
                }
                // A file gone from Hearth: its place has nowhere to go.
                Err(ApiError::Api { status: 404, .. }) => self.store.reader_place_sent(p.file_id, p.at)?,
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    /// A place Hearth got, written into the kept answer as Hearth now has
    /// it. The kept answer is what the reader opens at once (offline, or
    /// before Hearth answers); without this it kept the place of the last
    /// open, older than the one just sent, so the next open drew there
    /// and then moved to Hearth's (its own) newer place: a second
    /// navigation in every open after a place was saved, and an open
    /// offline at the older place. A later answer from Hearth (a place
    /// from another device) replaces it as before.
    fn keep_sent_place(&self, p: &ReaderPlace) -> Result<(), Error> {
        let Some((etag, json)) = self.store.reader_book(p.file_id)? else { return Ok(()) };
        let Ok(mut opened) = serde_json::from_str::<types::Opened>(&json) else { return Ok(()) };
        opened.progress.position = position_of(p);
        opened.progress.percent = p.percent;
        let json = serde_json::to_string(&opened).map_err(|e| ApiError::Decode(e.to_string()))?;
        self.store.reader_put_book(p.file_id, &etag, &json)?;
        Ok(())
    }

    /// The device's place for a file while Hearth has not got it.
    fn pending_place(&self, file_id: i64) -> Result<Option<ReaderPlace>, Error> {
        Ok(self.store.reader_places_pending()?.into_iter().find(|p| p.file_id == file_id))
    }
}

/// A saved place's position as Hearth's JSON (null when unreadable).
fn position_of(p: &ReaderPlace) -> serde_json::Value {
    serde_json::from_str(&p.position).unwrap_or(serde_json::Value::Null)
}

/// Offline is no failure for a step that can wait.
fn offline_ok(e: Error) -> Result<(), Error> {
    match e {
        Error::Api(ApiError::Offline) => Ok(()),
        e => Err(e),
    }
}
