//! The Library and reader part of the interface: the shelf and shelves
//! (from the device, then Hearth), a file opened with its place, chapters'
//! text as quotes for the drawn page, places saved, and read aloud's run
//! ([`ReadAloud`]), converted to records UniFFI carries. The logic is
//! hearth-core-reader's.

use super::{CoreError, Hearth};
use hearth_core_api::Client;
use hearth_core_reader::place::Place;
use hearth_core_reader::text::Quote;
use hearth_core_reader::{self as reader, Aloud, Book, Reader};
use hearth_core_store::{ReaderItem, ReaderShelf};
use std::sync::Arc;

impl From<reader::Error> for CoreError {
    fn from(e: reader::Error) -> Self {
        match e {
            reader::Error::Api(a) => a.into(),
            reader::Error::Store(s) => CoreError::Internal { message: s.to_string() },
            reader::Error::NotKept => CoreError::Offline,
        }
    }
}

/// What kind of file a Library file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum BookKind {
    /// An EPUB book.
    Epub,
    /// A PDF.
    Pdf,
    /// A kind this build does not know (a newer Hearth's).
    Other,
}

fn kind_of(k: &str) -> BookKind {
    match k {
        "epub" => BookKind::Epub,
        "pdf" => BookKind::Pdf,
        _ => BookKind::Other,
    }
}

/// A file on the shelf.
#[derive(Debug, Clone, uniffi::Record)]
pub struct LibraryBook {
    /// Hearth's file id.
    pub file_id: i64,
    /// The file's path (its cover is the file's thumbnail; its bytes
    /// come from `open_file`).
    pub path: String,
    /// The file's name.
    pub name: String,
    /// What kind of file.
    pub kind: BookKind,
    /// The title.
    pub title: String,
    /// The author, or empty.
    pub author: String,
    /// How far through, 0 to 100.
    pub percent: f64,
    /// Last read on, Unix milliseconds (0: never).
    pub read_at_ms: i64,
    /// First opened, Unix milliseconds.
    pub opened_at_ms: i64,
    /// How many highlights.
    pub marks: i64,
    /// The shelves it is on.
    pub shelves: Vec<i64>,
}

impl From<ReaderItem> for LibraryBook {
    fn from(it: ReaderItem) -> Self {
        LibraryBook {
            file_id: it.file_id,
            kind: kind_of(&it.kind),
            path: it.path,
            name: it.name,
            title: it.title,
            author: it.author,
            percent: it.percent,
            read_at_ms: it.read_at,
            opened_at_ms: it.opened_at,
            marks: it.marks,
            shelves: it.shelves,
        }
    }
}

/// One of the person's shelves.
#[derive(Debug, Clone, uniffi::Record)]
pub struct LibraryShelf {
    /// Hearth's id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// How many files are on it.
    pub files: i64,
}

impl From<ReaderShelf> for LibraryShelf {
    fn from(s: ReaderShelf) -> Self {
        LibraryShelf { id: s.id, name: s.name, files: s.files }
    }
}

/// A chapter of an EPUB, in Hearth's reading order.
#[derive(Debug, Clone, uniffi::Record)]
pub struct BookChapter {
    /// Its title.
    pub title: String,
    /// Its size (how far through a place is).
    pub weight: i64,
    /// Part of the reading order (not a note or an aside read apart).
    pub linear: bool,
    /// Its page in the EPUB reader's reading order (Readium's, the
    /// linear chapters); none when not linear.
    pub reading_index: Option<u32>,
}

/// An entry of a book's contents, flattened (depth 0 at the top).
#[derive(Debug, Clone, uniffi::Record)]
pub struct BookTocEntry {
    /// Its title.
    pub title: String,
    /// The chapter it goes to.
    pub chapter: i64,
    /// The place in the chapter (an id in the book's own file), or empty.
    pub fragment: String,
    /// How deep it is.
    pub depth: u32,
}

/// Where a file opens.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum BookPlace {
    /// Never read: the start.
    Start,
    /// In an EPUB.
    Epub {
        /// Hearth's chapter.
        chapter: i64,
        /// Its page in the reading order.
        reading_index: Option<u32>,
        /// How far into the chapter, 0 to 1.
        at: f64,
        /// The first character shown, when known (UTF-16 units).
        offset: Option<u32>,
    },
    /// In a PDF.
    Pdf {
        /// The page, from 1.
        page: i64,
        /// How far down it, 0 to 1.
        at: f64,
    },
}

/// A place's words with their surroundings: Readium's locator text, by
/// which the drawn page finds the place.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TextQuote {
    /// What comes before the words.
    pub before: String,
    /// The words.
    pub highlight: String,
    /// What comes after them.
    pub after: String,
}

impl From<Quote> for TextQuote {
    fn from(q: Quote) -> Self {
        TextQuote { before: q.before, highlight: q.highlight, after: q.after }
    }
}

/// A highlight in an EPUB chapter.
#[derive(Debug, Clone, uniffi::Record)]
pub struct BookMark {
    /// Hearth's id.
    pub id: i64,
    /// The chapter.
    pub chapter: i64,
    /// Where it starts in the chapter's text.
    pub start: u32,
    /// Where it ends.
    pub end: u32,
    /// `yellow`, `green`, `blue`, `pink` or `purple`.
    pub color: String,
    /// `highlight`, `underline` or `strike`.
    pub style: String,
    /// The person's note on it.
    pub note: String,
}

/// A file opened in the reader.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ReaderBook {
    /// Hearth's file id.
    pub file_id: i64,
    /// The file's path.
    pub path: String,
    /// What kind of file.
    pub kind: BookKind,
    /// The title.
    pub title: String,
    /// The author, or empty.
    pub author: String,
    /// The book's language (`en`, `es-MX`), or empty.
    pub language: String,
    /// An EPUB's chapters.
    pub chapters: Vec<BookChapter>,
    /// An EPUB's contents.
    pub toc: Vec<BookTocEntry>,
    /// Where it opens.
    pub place: BookPlace,
    /// How far through that is, 0 to 100.
    pub percent: f64,
    /// An EPUB's highlights.
    pub marks: Vec<BookMark>,
}

fn book_of(b: &Book) -> ReaderBook {
    let o = &b.opened;
    let chapters = b
        .chapters()
        .iter()
        .enumerate()
        .map(|(i, c)| BookChapter {
            title: c.title.clone(),
            weight: c.weight,
            linear: c.linear,
            reading_index: b.reading_index(i as i64),
        })
        .collect();
    let mut toc = Vec::new();
    flatten_toc(o.toc.as_deref().unwrap_or_default(), 0, &mut toc);
    let place = match b.place {
        None => BookPlace::Start,
        Some(Place::Epub(p)) => BookPlace::Epub {
            chapter: p.chapter,
            reading_index: b.reading_index(p.chapter),
            at: p.at,
            offset: p.offset.and_then(|o| u32::try_from(o).ok()),
        },
        Some(Place::Pdf(p)) => BookPlace::Pdf { page: p.page, at: p.at },
    };
    let marks = o
        .marks
        .iter()
        .filter_map(|m| {
            let a = &m.anchor;
            Some(BookMark {
                id: m.id,
                chapter: a.get("chapter")?.as_i64()?,
                start: u32::try_from(a.get("start")?.as_i64()?).ok()?,
                end: u32::try_from(a.get("end")?.as_i64()?).ok()?,
                color: m.color.clone(),
                style: m.style.clone(),
                note: m.note.clone(),
            })
        })
        .collect();
    ReaderBook {
        file_id: o.file.id,
        path: o.file.path.clone(),
        kind: kind_of(&o.kind),
        title: o.title.clone(),
        author: o.author.clone().unwrap_or_default(),
        language: o.language.clone().unwrap_or_default(),
        chapters,
        toc,
        place,
        percent: b.percent,
        marks,
    }
}

fn flatten_toc(entries: &[hearth_core_api::types::TOCEntry], depth: u32, out: &mut Vec<BookTocEntry>) {
    for e in entries {
        out.push(BookTocEntry {
            title: e.title.clone(),
            chapter: e.chapter,
            fragment: e.fragment.clone().unwrap_or_default(),
            depth,
        });
        flatten_toc(e.children.as_deref().unwrap_or_default(), depth + 1, out);
    }
}

/// A piece read aloud.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AloudPieceInfo {
    /// Hearth's chapter.
    pub chapter: i64,
    /// The chapter's page in the reading order.
    pub reading_index: Option<u32>,
    /// Where it starts in the chapter's text (UTF-16 units).
    pub start: u32,
    /// Where it ends.
    pub end: u32,
    /// How far into the chapter's text it starts (0..1), to compare with
    /// the page's progression.
    pub at: f64,
    /// The words to speak.
    pub text: String,
    /// The words with their surroundings, to show them on the page.
    pub quote: TextQuote,
}

/// A piece of text to read aloud and where it is (UTF-16 units).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpeechPiece {
    /// Its words.
    pub text: String,
    /// Where they start.
    pub start: u32,
    /// Where they end.
    pub end: u32,
}

/// Cuts text into the pieces read aloud, as the web does (sentences,
/// short ones joined, long ones cut).
#[uniffi::export]
pub fn speech_pieces(text: String) -> Vec<SpeechPiece> {
    reader::speech::sentences(&text)
        .into_iter()
        .map(|p| SpeechPiece { text: p.text, start: p.start as u32, end: p.end as u32 })
        .collect()
}

/// Read aloud's choices on this device: the system voice's identifier
/// (empty: the system's own voice for the book's language) and the speed
/// (1 is the voice's normal pace).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SpeechSettings {
    /// The voice's identifier on this device, or empty.
    pub voice: String,
    /// The speed, 0.5 to 3.
    pub speed: f64,
}

/// The settings' names in the store, and the speed's bounds (the web's).
const VOICE: &str = "reader.voice";
const SPEED: &str = "reader.speed";
const SPEEDS: (f64, f64) = (0.5, 3.0);

/// A run of read aloud through a book: the platform speaks each piece
/// with the system's voice and calls `next` when it ends.
#[derive(uniffi::Object)]
pub struct ReadAloud {
    run: tokio::sync::Mutex<Aloud>,
    book: Book,
    /// The session it began in.
    api: Client,
    hearth: Arc<Hearth>,
}

impl ReadAloud {
    fn info(&self, p: reader::AloudPiece) -> AloudPieceInfo {
        AloudPieceInfo {
            reading_index: self.book.reading_index(p.chapter),
            chapter: p.chapter,
            start: p.start as u32,
            end: p.end as u32,
            at: p.at,
            text: p.text,
            quote: p.quote.into(),
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl ReadAloud {
    /// Starts at the piece holding `offset` in `chapter` (the first
    /// character on screen, or a place tapped). None: nothing left to read.
    pub async fn start(&self, chapter: i64, offset: u32) -> Result<Option<AloudPieceInfo>, CoreError> {
        let r = self.hearth.reader()?;
        let mut run = self.run.lock().await;
        let p = run.start(&r, &self.api, chapter, offset as usize).await;
        Ok(self.hearth.signed_out_check(p)?.map(|p| self.info(p)))
    }

    /// The next piece, chapter after chapter. None: the book ended.
    pub async fn next(&self) -> Result<Option<AloudPieceInfo>, CoreError> {
        let r = self.hearth.reader()?;
        let mut run = self.run.lock().await;
        let p = run.next(&r, &self.api).await;
        Ok(self.hearth.signed_out_check(p)?.map(|p| self.info(p)))
    }

    /// The piece before.
    pub async fn previous(&self) -> Option<AloudPieceInfo> {
        let p = self.run.lock().await.previous();
        p.map(|p| self.info(p))
    }

    /// The piece being read.
    pub async fn current(&self) -> Option<AloudPieceInfo> {
        let p = self.run.lock().await.current();
        p.map(|p| self.info(p))
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Hearth {
    /// Whether Hearth's Library was ever read on this device.
    pub fn reader_listed(&self) -> Result<bool, CoreError> {
        Ok(self.reader()?.listed()?)
    }

    /// The shelf from the device, in Hearth's order (latest opened first).
    pub fn reader_items(&self) -> Result<Vec<LibraryBook>, CoreError> {
        Ok(self.reader()?.items()?.into_iter().map(Into::into).collect())
    }

    /// Continue reading: read on last and not finished, at most four.
    pub fn reader_continue(&self) -> Result<Vec<LibraryBook>, CoreError> {
        Ok(self.reader()?.continue_reading()?.into_iter().map(Into::into).collect())
    }

    /// The shelves from the device.
    pub fn reader_shelves(&self) -> Result<Vec<LibraryShelf>, CoreError> {
        Ok(self.reader()?.shelves()?.into_iter().map(Into::into).collect())
    }

    /// Brings the shelf and shelves up to date (places saved offline go
    /// first). Answers whether the shelf changed.
    pub async fn reader_refresh(&self) -> Result<bool, CoreError> {
        let r = self.reader()?.refresh(&self.session.api()).await;
        self.signed_out_check(r)
    }

    /// Takes a file out of the Library.
    pub async fn reader_forget(&self, file_id: i64) -> Result<(), CoreError> {
        let r = self.reader()?.forget(&self.session.api(), file_id).await;
        self.signed_out_check(r)
    }

    /// Puts a file on a shelf (`on`) or takes it off.
    pub async fn reader_shelve(&self, shelf: i64, file_id: i64, on: bool) -> Result<(), CoreError> {
        let r = self.reader()?.shelve(&self.session.api(), shelf, file_id, on).await;
        self.signed_out_check(r)
    }

    /// Makes a shelf.
    pub async fn reader_shelf_add(&self, name: String) -> Result<LibraryShelf, CoreError> {
        let r = self.reader()?.add_shelf(&self.session.api(), &name).await;
        Ok(self.signed_out_check(r)?.into())
    }

    /// Renames a shelf.
    pub async fn reader_shelf_rename(&self, shelf: i64, name: String) -> Result<(), CoreError> {
        let r = self.reader()?.rename_shelf(&self.session.api(), shelf, &name).await;
        self.signed_out_check(r)
    }

    /// Removes a shelf (its files stay in the Library).
    pub async fn reader_shelf_delete(&self, shelf: i64) -> Result<(), CoreError> {
        let r = self.reader()?.delete_shelf(&self.session.api(), shelf).await;
        self.signed_out_check(r)
    }

    /// A file as last opened on this device, without asking Hearth (the
    /// reader's first frame). None: never opened here.
    pub fn reader_book_kept(&self, file_id: i64) -> Result<Option<ReaderBook>, CoreError> {
        Ok(self.reader()?.book_kept(file_id)?.as_ref().map(book_of))
    }

    /// Opens a file in the reader on Hearth (which puts it in the
    /// Library); offline, the kept one.
    pub async fn reader_open(&self, file_id: i64) -> Result<ReaderBook, CoreError> {
        let r = self.reader()?.open(&self.session.api(), file_id).await;
        Ok(book_of(&self.signed_out_check(r)?))
    }

    /// Keeps a Library file offline (its bytes, and an EPUB's chapters'
    /// text for read aloud and places), or lets it go.
    pub async fn reader_keep_offline(&self, file_id: i64, on: bool) -> Result<(), CoreError> {
        let r = self.reader()?;
        let api = self.session.api();
        let item = r.item(file_id)?.ok_or(CoreError::Internal { message: "not in the Library".into() })?;
        self.keep_offline(item.path, on)?;
        if on && item.kind == "epub" {
            let book = self.kept_or_opened(&api, &r, file_id).await?;
            let k = r.keep_chapters(&api, &book).await;
            self.signed_out_check(k)?;
        }
        Ok(())
    }

    /// Whether a Library file is kept offline (itself or its folder).
    pub fn reader_kept_offline(&self, file_id: i64) -> Result<bool, CoreError> {
        let Some(item) = self.reader()?.item(file_id)? else { return Ok(false) };
        Ok(self.kept_by(item.path)?.is_some())
    }

    /// The words at `offset` in a chapter and what is around them: where
    /// the drawn page goes to open at a place. Reads the chapter from
    /// Hearth when it is not on the device.
    pub async fn reader_place_quote(&self, file_id: i64, chapter: i64, offset: u32) -> Result<TextQuote, CoreError> {
        let r = self.reader()?;
        let api = self.session.api();
        let book = self.kept_or_opened(&api, &r, file_id).await?;
        let t = r.chapter(&api, &book, chapter).await;
        Ok(self.signed_out_check(t)?.quote_from(offset as usize).into())
    }

    /// A highlight's words with their surroundings, from the chapter's
    /// text on the device (none when it is not there yet).
    pub fn reader_quote(
        &self,
        file_id: i64,
        chapter: i64,
        start: u32,
        end: u32,
    ) -> Result<Option<TextQuote>, CoreError> {
        let r = self.reader()?;
        let Some(book) = r.book_kept(file_id)? else { return Ok(None) };
        Ok(r.chapter_kept(&book, chapter)?.map(|t| t.quote(start as usize, end as usize).into()))
    }

    /// Where words seen on the page (the first element shown) start in a
    /// chapter's text on the device, for read aloud's start. `at` is the
    /// share of the chapter above the screen (Readium's progression): it
    /// picks between words that occur twice, and when the words are empty
    /// or not in the text, the place is that share of the text. None: the
    /// chapter's text is not on the device (`reader_chapter_ready` first).
    pub fn reader_locate(
        &self,
        file_id: i64,
        chapter: i64,
        before: String,
        words: String,
        at: f64,
    ) -> Result<Option<u32>, CoreError> {
        let r = self.reader()?;
        let Some(book) = r.book_kept(file_id)? else { return Ok(None) };
        let Some(text) = r.chapter_kept(&book, chapter)? else { return Ok(None) };
        let near = (at.clamp(0.0, 1.0) * text.len() as f64) as usize;
        Ok(Some(text.locate(&before, &words, near).unwrap_or(near) as u32))
    }

    /// Reads a chapter's text onto the device ahead of need (the chapter
    /// shown and the next: places and read aloud then work offline).
    pub async fn reader_chapter_ready(&self, file_id: i64, chapter: i64) -> Result<(), CoreError> {
        let r = self.reader()?;
        let api = self.session.api();
        let book = self.kept_or_opened(&api, &r, file_id).await?;
        let t = r.chapter(&api, &book, chapter).await;
        self.signed_out_check(t).map(|_| ())
    }

    /// Saves where one is in an EPUB (on the device at once; to Hearth
    /// with `reader_send_places`): the chapter, how far into it, and the
    /// first words shown. Answers how far through the book that is.
    pub fn reader_save_epub_place(
        &self,
        file_id: i64,
        chapter: i64,
        at: f64,
        words: Option<String>,
    ) -> Result<f64, CoreError> {
        let r = self.reader()?;
        let book = r.book_kept(file_id)?.ok_or(CoreError::Offline)?;
        Ok(r.save_epub_place(&book, chapter, at, words.as_deref())?)
    }

    /// Saves where one is in a PDF of `pages` pages.
    pub fn reader_save_pdf_place(&self, file_id: i64, page: i64, at: f64, pages: i64) -> Result<f64, CoreError> {
        let r = self.reader()?;
        let book = r.book_kept(file_id)?.ok_or(CoreError::Offline)?;
        Ok(r.save_pdf_place(&book, page, at, pages)?)
    }

    /// Sends the places Hearth has not got (offline, they wait).
    pub async fn reader_send_places(&self) -> Result<(), CoreError> {
        let r = self.reader()?.send_places(&self.session.api()).await;
        self.signed_out_check(r)
    }

    /// A run of read aloud through a file opened on this device.
    pub fn reader_aloud(self: Arc<Self>, file_id: i64) -> Result<Arc<ReadAloud>, CoreError> {
        let book = self.reader()?.book_kept(file_id)?.ok_or(CoreError::Offline)?;
        Ok(Arc::new(ReadAloud {
            run: tokio::sync::Mutex::new(Aloud::new(book.clone())),
            book,
            api: self.session.api(),
            hearth: self,
        }))
    }

    /// Read aloud's voice and speed on this device.
    pub fn reader_speech(&self) -> Result<SpeechSettings, CoreError> {
        let store = self.files()?.shared_store();
        let voice = store.setting(VOICE)?.unwrap_or_default();
        let speed = store.setting(SPEED)?.and_then(|s| s.parse().ok()).unwrap_or(1.0);
        Ok(SpeechSettings { voice, speed })
    }

    /// Sets read aloud's voice and speed (the speed kept within 0.5 to 3).
    pub fn reader_set_speech(&self, settings: SpeechSettings) -> Result<(), CoreError> {
        let store = self.files()?.shared_store();
        store.set_setting(VOICE, &settings.voice)?;
        store.set_setting(SPEED, &settings.speed.clamp(SPEEDS.0, SPEEDS.1).to_string())?;
        Ok(())
    }
}

impl Hearth {
    /// The account's Library, over its store.
    fn reader(&self) -> Result<Reader, CoreError> {
        Ok(Reader::new(self.files()?.shared_store()))
    }

    /// A file as kept on the device, else opened on Hearth.
    async fn kept_or_opened(&self, api: &Client, r: &Reader, file_id: i64) -> Result<Book, CoreError> {
        if let Some(b) = r.book_kept(file_id)? {
            return Ok(b);
        }
        let b = r.open(api, file_id).await;
        self.signed_out_check(b)
    }
}
