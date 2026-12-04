//! Read aloud's run through an EPUB: the pieces (the web's sentences) from
//! the first one on screen, then chapter after chapter to the book's end,
//! as the web's read aloud goes on (web/src/screens/reader/aloud.ts and
//! Epub.tsx readSource). The apps speak each piece with the system's
//! voice and show it on the page by its quote; the run itself, and so
//! what a piece is, is the same on every platform.

use crate::Error;
use crate::book::Book;
use crate::library::Reader;
use crate::speech::sentences;
use crate::text::Quote;
use hearth_core_api::Client;

/// One piece read aloud.
#[derive(Debug, Clone, PartialEq)]
pub struct AloudPiece {
    /// The chapter it is in.
    pub chapter: i64,
    /// Where it starts in the chapter's text (UTF-16 units).
    pub start: usize,
    /// Where it ends.
    pub end: usize,
    /// How far into the chapter's text it starts (start / length, 0..1),
    /// for an app to tell whether it is on screen from Readium's
    /// progression.
    pub at: f64,
    /// Its words, as spoken.
    pub text: String,
    /// Its words with what is around them, to show it on the page.
    pub quote: Quote,
}

/// A run of read aloud through one book.
pub struct Aloud {
    book: Book,
    /// The pieces of the chapters read so far, from where the run began.
    pieces: Vec<AloudPiece>,
    /// The piece being read.
    at: usize,
    /// The last chapter whose pieces are in `pieces`.
    last_chapter: i64,
}

impl Aloud {
    /// A run through `book`, not started.
    pub fn new(book: Book) -> Self {
        Aloud { book, pieces: Vec::new(), at: 0, last_chapter: -1 }
    }

    /// Starts reading at the piece that holds `offset` in `chapter` (the
    /// first character on screen, or where the person tapped): the first
    /// piece that ends after it. A chapter with nothing to read goes on
    /// to the next. None: nothing left to read in the book.
    pub async fn start(
        &mut self,
        reader: &Reader,
        api: &Client,
        chapter: i64,
        offset: usize,
    ) -> Result<Option<AloudPiece>, Error> {
        self.pieces.clear();
        self.at = 0;
        self.last_chapter = chapter - 1;
        let text = reader.chapter(api, &self.book, chapter).await?;
        self.last_chapter = chapter;
        let first: Vec<AloudPiece> = pieces_of(chapter, &text).into_iter().filter(|p| p.end > offset).collect();
        self.pieces = first;
        if self.pieces.is_empty() {
            return self.load_next(reader, api).await;
        }
        Ok(self.current())
    }

    /// The piece being read.
    pub fn current(&self) -> Option<AloudPiece> {
        self.pieces.get(self.at).cloned()
    }

    /// The next piece, reading the next chapter when this one is done.
    /// None: the book ended.
    pub async fn next(&mut self, reader: &Reader, api: &Client) -> Result<Option<AloudPiece>, Error> {
        if self.at + 1 < self.pieces.len() {
            self.at += 1;
            return Ok(self.current());
        }
        self.load_next(reader, api).await
    }

    /// The piece before (the first one stays the first).
    pub fn previous(&mut self) -> Option<AloudPiece> {
        self.at = self.at.saturating_sub(1);
        self.current()
    }

    /// Reads the linear chapters after the last one read until one has
    /// something to read, and moves to its first piece.
    async fn load_next(&mut self, reader: &Reader, api: &Client) -> Result<Option<AloudPiece>, Error> {
        while let Some(next) = self.book.next_linear(self.last_chapter) {
            let text = reader.chapter(api, &self.book, next).await?;
            self.last_chapter = next;
            let more = pieces_of(next, &text);
            if !more.is_empty() {
                self.at = self.pieces.len();
                self.pieces.extend(more);
                return Ok(self.current());
            }
        }
        // The end: the run stays on its last piece.
        Ok(None)
    }
}

/// A chapter's pieces with their quotes.
fn pieces_of(chapter: i64, text: &crate::text::ChapterText) -> Vec<AloudPiece> {
    // Not empty whenever there are pieces at all.
    let len = text.len().max(1) as f64;
    sentences(&text.text())
        .into_iter()
        .map(|p| AloudPiece {
            chapter,
            quote: text.quote(p.start, p.end),
            start: p.start,
            end: p.end,
            at: p.start as f64 / len,
            text: p.text,
        })
        .collect()
}
