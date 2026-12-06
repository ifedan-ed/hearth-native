//! A page's text as the engine's text layer reads it (the same reading the
//! web's find and the server's comments use): glyphs with their boxes in
//! view space, line by line. Selections become the quads a highlight
//! takes and the page fractions the reader's marks keep; search reads
//! every page on several threads and hands out each page's hits in page
//! order as soon as the pages before it are done.

use crate::{Pdf, PdfError};
use pdfcraft_render::text::TextFilter;
use pdfcraft_render::{PageInfo, PageRenderer, RenderConfig};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

/// One glyph of a page: its text and its box in view space.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    /// One character, or several for a ligature.
    pub text: String,
    /// `[x0, y0, x1, y1]` in view space.
    pub rect: [f64; 4],
    /// The line it is on (lines in reading order, from 0).
    pub line: u32,
    /// A word break comes before it on its line.
    pub space_before: bool,
}

/// A page's text.
#[derive(Debug, Clone, PartialEq)]
pub struct PageText {
    /// The glyphs in reading order.
    pub glyphs: Vec<Glyph>,
    /// The page's content was cut at the engine's limits: some text is
    /// missing, and a search over it can miss.
    pub truncated: bool,
}

/// How a search matches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchOptions {
    /// Letters must match in case.
    pub case_sensitive: bool,
    /// Only where no letter or digit adjoins the match.
    pub whole_words: bool,
}

/// One place a search found.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// The page, 0-based.
    pub page: u32,
    /// The glyphs found: `start..end` of the page's [`PageText::glyphs`].
    pub start: u32,
    /// See `start`.
    pub end: u32,
    /// One quad per line the hit covers, in view space, as a highlight
    /// takes them ([`Pdf::add_markup`]).
    pub quads: Vec<[f64; 8]>,
    /// The words around the hit on one line, for the list of hits.
    pub context: String,
}

/// What a search's listener hears. Each returns `false` to stop the search.
pub trait SearchSink {
    /// A hit, in page order and in order on its page.
    fn hit(&mut self, hit: Hit) -> bool;
    /// Every page up to and including `page` has been searched.
    fn page_done(&mut self, page: u32) -> bool;
}

/// How a search ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDone {
    /// Hits handed out.
    pub hits: u32,
    /// Pages searched (in order from the first).
    pub pages: u32,
    /// The listener stopped it before the last page.
    pub stopped: bool,
    /// Pages whose text the engine could not read (searched as empty).
    pub unreadable: Vec<u32>,
}

/// The characters of context kept on each side of a hit.
const CONTEXT: usize = 40;

/// The most threads a search reads pages on (the engine's own text
/// extraction uses as many).
const MAX_WORKERS: usize = 8;

impl Pdf {
    /// The text of `page` (read once, then kept).
    pub fn page_text(&self, page: u32) -> Result<PageText, PdfError> {
        let text = self.engine_text(page)?;
        Ok(public_text(&text))
    }

    /// The glyph under a point in view space (or the nearest on the page
    /// within a line's reach), for starting a selection.
    pub fn glyph_at(&self, page: u32, x: f64, y: f64) -> Result<Option<u32>, PdfError> {
        let text = self.engine_text(page)?;
        Ok(text.glyph_at(x as f32, y as f32).or_else(|| text.nearest(x as f32, y as f32)).map(|i| i as u32))
    }

    /// The word around glyph `glyph`, as `start..end` glyphs (a double tap).
    pub fn word_at(&self, page: u32, glyph: u32) -> Result<Option<(u32, u32)>, PdfError> {
        let text = self.engine_text(page)?;
        Ok(text.word_at(glyph as usize).map(|(a, b)| (a as u32, b as u32 + 1)))
    }

    /// The text of glyphs `start..end` of `page`, as copied.
    pub fn text_of(&self, page: u32, start: u32, end: u32) -> Result<String, PdfError> {
        let text = self.engine_text(page)?;
        Ok(text.text_of(glyph_range(&text, start, end)?))
    }

    /// The quads (view space) a highlight of glyphs `start..end` takes:
    /// one per line, as the server marks found text.
    pub fn selection_quads(&self, page: u32, start: u32, end: u32) -> Result<Vec<[f64; 8]>, PdfError> {
        let text = self.engine_text(page)?;
        Ok(view_quads(&text, glyph_range(&text, start, end)?))
    }

    /// Glyphs `start..end` as the reader's mark anchor keeps them on the
    /// web: one box per line as fractions of the page shown (top-left
    /// origin), rounded to 1/10000; with the page numbered from 1, this
    /// is Hearth's `{"page": n, "rects": [...]}` (reader-mark-add).
    pub fn mark_rects(&self, page: u32, start: u32, end: u32) -> Result<Vec<[f64; 4]>, PdfError> {
        let text = self.engine_text(page)?;
        let info = self.page(page)?;
        let (w, h) = (f64::from(info.width), f64::from(info.height));
        let clip = |v: f64| (v.clamp(0.0, 1.0) * 10000.0).round() / 10000.0;
        Ok(text
            .line_rects(glyph_range(&text, start, end)?)
            .into_iter()
            .map(|r| {
                [
                    clip(f64::from(r[0]) / w),
                    clip(f64::from(r[1]) / h),
                    clip(f64::from(r[2]) / w),
                    clip(f64::from(r[3]) / h),
                ]
            })
            .collect())
    }

    /// A search over this PDF as it was last saved, which can run on its
    /// own threads while the document is used (it holds its own copy of
    /// the bytes' handle, not the document).
    pub fn searcher(&self) -> Searcher {
        Searcher {
            bytes: self.saved.clone(),
            password: self.password.as_deref().map(Arc::from),
            pages: self.pages.clone(),
            known: self.texts.lock().map(|t| t.clone()).unwrap_or_default(),
        }
    }

    /// The engine's text of `page`, from the cache or read now.
    pub(crate) fn engine_text(&self, page: u32) -> Result<Arc<pdfcraft_render::PageText>, PdfError> {
        self.page(page)?;
        let key = page as usize;
        if let Some(t) = self.texts.lock().ok().and_then(|t| t.get(&key).cloned()) {
            return Ok(t);
        }
        let mut reader = self.reader.lock().map_err(|_| PdfError::Engine("the text reader failed before".into()))?;
        let text = Arc::new(reader.filtered_text(key, TextFilter::default()).map_err(PdfError::Engine)?);
        if let Ok(mut t) = self.texts.lock() {
            t.insert(key, text.clone());
        }
        Ok(text)
    }

    /// Forgets the text read so far and reads the saved bytes afresh
    /// (after a save: values and comments are part of the text layer).
    pub(crate) fn reset_text(&mut self) {
        self.reader = std::sync::Mutex::new(crate::reader_for(&self.saved, self.password.as_deref()));
        self.texts = std::sync::Mutex::new(std::collections::HashMap::new());
    }
}

/// A search over a PDF's saved bytes (see [`Pdf::searcher`]).
pub struct Searcher {
    bytes: Arc<Vec<u8>>,
    password: Option<Arc<str>>,
    pages: Vec<PageInfo>,
    /// Pages already read by the document, not read again.
    known: std::collections::HashMap<usize, Arc<pdfcraft_render::PageText>>,
}

/// One page's outcome, from a worker to the collector.
type PageHits = (usize, Result<Vec<Hit>, String>);

impl Searcher {
    /// Searches every page for `query`, telling `sink` of each hit as soon
    /// as every page before it is done. Pages are read on up to
    /// [`MAX_WORKERS`] threads, each with its own reader of the bytes; the
    /// threads stop when the sink says stop.
    pub fn run(&self, query: &str, options: SearchOptions, sink: &mut dyn SearchSink) -> SearchDone {
        let mut done = SearchDone { hits: 0, pages: 0, stopped: false, unreadable: Vec::new() };
        let needle = query.trim();
        if needle.is_empty() || self.pages.is_empty() {
            return done;
        }
        let workers =
            std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, MAX_WORKERS).min(self.pages.len());
        let (next, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<PageHits>();
        std::thread::scope(|s| {
            for _ in 0..workers {
                let tx = tx.clone();
                let (next, stop) = (&next, &stop);
                s.spawn(move || self.work(needle, options, next, stop, &tx));
            }
            drop(tx);
            // Pages arrive in any order; hand them out in page order.
            let mut waiting: BTreeMap<usize, Result<Vec<Hit>, String>> = BTreeMap::new();
            for (page, hits) in rx {
                waiting.insert(page, hits);
                while let Some(hits) = waiting.remove(&(done.pages as usize)) {
                    let page = done.pages;
                    let hits = hits.unwrap_or_else(|_| {
                        done.unreadable.push(page);
                        Vec::new()
                    });
                    let mut cut = false;
                    for hit in hits {
                        done.hits += 1;
                        if !sink.hit(hit) {
                            cut = true;
                            break;
                        }
                    }
                    if !cut {
                        done.pages += 1;
                    }
                    let last = done.pages as usize == self.pages.len();
                    if cut || !sink.page_done(page) {
                        done.stopped = !last;
                        stop.store(true, Ordering::Relaxed);
                        return;
                    }
                }
            }
        });
        done
    }

    /// One thread's share: the next unread page until none is left or
    /// the search is stopped.
    fn work(
        &self,
        needle: &str,
        options: SearchOptions,
        next: &AtomicUsize,
        stop: &AtomicBool,
        tx: &mpsc::Sender<PageHits>,
    ) {
        let mut reader: Option<PageRenderer> = None;
        loop {
            let page = next.fetch_add(1, Ordering::Relaxed);
            if page >= self.pages.len() || stop.load(Ordering::Relaxed) {
                return;
            }
            let text = match self.known.get(&page) {
                Some(t) => Ok(t.clone()),
                None => reader
                    .get_or_insert_with(|| {
                        PageRenderer::new(
                            self.bytes.clone(),
                            RenderConfig { password: self.password.clone(), ..Default::default() },
                        )
                    })
                    .filtered_text(page, TextFilter::default())
                    .map(Arc::new),
            };
            let hits = text.map(|t| hits_on(&t, page as u32, needle, options));
            if tx.send((page, hits)).is_err() {
                return;
            }
        }
    }
}

/// The hits of `needle` on one page, with the find bar's rules (the
/// engine's `find_opts`: case folded unless asked, any run of whitespace
/// matching one space).
fn hits_on(text: &pdfcraft_render::PageText, page: u32, needle: &str, options: SearchOptions) -> Vec<Hit> {
    text.find_opts(needle, options.case_sensitive, options.whole_words)
        .into_iter()
        .map(|r| Hit {
            page,
            start: r.start as u32,
            end: r.end as u32,
            quads: view_quads(text, r.clone()),
            context: context(text, r),
        })
        .collect()
}

/// The words around `range` on its own line, on one line of text: up to
/// [`CONTEXT`] characters each side, kept to the hit's line and cut only
/// between words (a hit across lines takes the lines it spans).
fn context(text: &pdfcraft_render::PageText, range: Range<usize>) -> String {
    let line = |i: usize| text.line_of.get(i).copied();
    let blank = |i: usize| text.glyphs.get(i).is_some_and(|g| g.text.trim().is_empty());
    // A cut before glyph `i` falls between words when `i` begins its line,
    // has a space before it (a flag, or a space glyph on either side).
    let starts_word = |i: usize| {
        i == 0
            || line(i) != line(i - 1)
            || text.space_before.get(i).copied().unwrap_or(false)
            || blank(i)
            || blank(i - 1)
    };
    let mut from = range.start.saturating_sub(CONTEXT);
    while from < range.start && (line(from) != line(range.start) || !starts_word(from)) {
        from += 1;
    }
    let last = range.end.saturating_sub(1).max(range.start);
    let mut to = (range.end + CONTEXT).min(text.glyphs.len());
    // `to` is past the end: the glyph at `to` must start a word (or the
    // text end there), and the kept glyphs stay on the hit's last line.
    while to > range.end && (line(to - 1) != line(last) || (to < text.glyphs.len() && !starts_word(to))) {
        to -= 1;
    }
    text.text_of(from..to).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One quad per line of `range`, in view space, corners in the order the
/// server's `quads` take them: top-left, top-right, bottom-left, bottom-right.
fn view_quads(text: &pdfcraft_render::PageText, range: Range<usize>) -> Vec<[f64; 8]> {
    text.line_rects(range)
        .into_iter()
        .map(|r| [r[0], r[1], r[2], r[1], r[0], r[3], r[2], r[3]].map(f64::from))
        .collect()
}

/// `start..end` checked against the page's glyphs.
fn glyph_range(text: &pdfcraft_render::PageText, start: u32, end: u32) -> Result<Range<usize>, PdfError> {
    let (start, end) = (start as usize, end as usize);
    if start < end && end <= text.glyphs.len() {
        Ok(start..end)
    } else {
        Err(PdfError::Invalid(format!("glyphs {start}..{end} are not on the page (it has {})", text.glyphs.len())))
    }
}

/// The engine's page text as this crate's.
fn public_text(text: &pdfcraft_render::PageText) -> PageText {
    let glyphs = text
        .glyphs
        .iter()
        .enumerate()
        .map(|(i, g)| Glyph {
            text: g.text.clone(),
            rect: g.rect.map(f64::from),
            line: text.line_of.get(i).copied().unwrap_or(0),
            space_before: text.space_before.get(i).copied().unwrap_or(false),
        })
        .collect();
    PageText { glyphs, truncated: text.truncated }
}
