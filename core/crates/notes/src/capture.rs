//! Quick capture: a page made in one step from what the person captured
//! (typed words, links, pictures, a recording with the system's
//! transcription of it), into the inbox, on the device at once and
//! offline too (docs/plans/native-everything.md, section 4).
//!
//! The page's words are written at once; what needs Hearth waits in the
//! Notes outbox and is added to the page once Hearth has it:
//!   - `file`: a picture or a recording, stored beside the page through
//!     Hearth's notes-page-file and added as a picture or file line;
//!   - `link`: a link's page read for its title and picture (link.rs),
//!     the title given to the page when it still has the stand-in title,
//!     the picture stored and added like a captured one.
//!
//! The files wait in the account's folder (`notes-capture/`), never in
//! the app's temporary places, so a capture survives the app stopping.

use crate::Error;
use crate::blocks::{Block, Kind};
use crate::lines::{self, Line, Run};
use crate::link;
use crate::sync::Notes;
use hearth_core_api::{Client, Error as ApiError};
use hearth_core_store::NotePageRow;
use std::path::{Path, PathBuf};

/// What was captured in one go.
#[derive(Debug, Clone, Default)]
pub struct Capture {
    /// Typed words. A line that is only a link's address is taken as a
    /// link.
    pub text: String,
    /// Links (a share sheet's addresses).
    pub links: Vec<String>,
    /// Pictures on the device (moved into the core's folder).
    pub pictures: Vec<PathBuf>,
    /// A recording on the device (moved into the core's folder).
    pub voice: Option<PathBuf>,
    /// The system's transcription of the recording, made on the device.
    pub transcript: String,
    /// The time of the capture, Unix milliseconds, and the person's
    /// offset from UTC in minutes (the titles' date and time).
    pub now_ms: i64,
    /// Minutes east of UTC.
    pub utc_offset_min: i32,
}

/// What a `file` item of the outbox holds.
#[derive(serde::Serialize, serde::Deserialize)]
struct FileItem {
    /// The file in the core's folder.
    local: PathBuf,
    /// Its name beside the page.
    name: String,
    /// A picture (else a file line).
    picture: bool,
}

/// What a `link` item of the outbox holds.
#[derive(serde::Serialize, serde::Deserialize)]
struct LinkItem {
    url: String,
    /// The title the page was given until the link's own is known
    /// (empty: the page has a title of its own, kept).
    stand_in: String,
}

/// Whether an outbox kind is a capture's (sent after its page).
pub(crate) fn is_capture(kind: &str) -> bool {
    kind == "file" || kind == "link"
}

impl Capture {
    /// The links: those given and the typed lines that are only an
    /// address, in order, once each.
    fn all_links(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let typed = self.text.lines().map(str::trim).filter(|l| link::is_address(l));
        for l in self.links.iter().map(|l| l.trim()).chain(typed) {
            if link::is_address(l) && !out.iter().any(|o| o == l) {
                out.push(l.to_string());
            }
        }
        out
    }

    /// The typed lines that are not links, blank ones at the ends gone.
    fn words(&self) -> Vec<&str> {
        let lines: Vec<&str> = self.text.lines().map(str::trim_end).filter(|l| !link::is_address(l.trim())).collect();
        let start = lines.iter().position(|l| !l.trim().is_empty()).unwrap_or(lines.len());
        let end = lines.iter().rposition(|l| !l.trim().is_empty()).map_or(start, |e| e + 1);
        lines[start..end].to_vec()
    }

    /// Whether anything was captured.
    pub fn is_empty(&self) -> bool {
        self.words().is_empty()
            && self.all_links().is_empty()
            && self.pictures.is_empty()
            && self.voice.is_none()
            && self.transcript.trim().is_empty()
    }

    /// The page's title and its first lines: the first typed line is the
    /// title (as the editors show a note's first line); else the first
    /// link's site until its page's title is read; else "Voice note" or
    /// "Photo" with the date and time, as scans are named.
    fn page(&self) -> (String, Vec<Block>) {
        let words = self.words();
        let links = self.all_links();
        let (title, body) = match words.split_first() {
            Some((first, rest)) => (first.trim().chars().take(120).collect(), rest.to_vec()),
            None => {
                let when = stamp(self.now_ms, self.utc_offset_min);
                let title = match links.first() {
                    Some(l) => link::site(l),
                    None if self.voice.is_some() || !self.transcript.trim().is_empty() => format!("Voice note {when}"),
                    None => format!("Photo {when}"),
                };
                (title, Vec::new())
            }
        };
        let mut blocks: Vec<Block> = body.iter().map(|l| paragraph(vec![plain(l)])).collect();
        for l in &links {
            blocks.push(paragraph(vec![Run { text: l.clone(), link: l.clone(), ..Default::default() }]));
        }
        let said = self.transcript.trim();
        if !said.is_empty() {
            blocks.push(paragraph(vec![plain(said)]));
        }
        (title, blocks)
    }
}

impl Notes {
    /// Makes a page of `c` in the inbox, on the device at once; its
    /// pictures, recording and links' pages follow once Hearth has the
    /// page ([`Notes::send_pending`]). Answers the page's id.
    pub fn capture(&self, c: &Capture) -> Result<String, Error> {
        if c.is_empty() {
            return Err(Error::Internal("nothing was captured".into()));
        }
        let (title, blocks) = c.page();
        let row = self.new_page(self.inbox_now()?)?;
        let session = crate::PageSession::open(self.store().clone(), self.sink().clone(), &row)?;
        session.set_title(&title);
        if !blocks.is_empty() {
            session.edit(0, 1, blocks)?;
        }
        // Kept as a page edited offline is (its row's title and first
        // words too): the next send makes it on Hearth.
        session.persist()?;
        self.queue_parts(&row, c, &title)?;
        self.sink().list_changed();
        Ok(row.id)
    }

    /// The capture's files moved into the core's folder and queued, then
    /// its links.
    fn queue_parts(&self, row: &NotePageRow, c: &Capture, title: &str) -> Result<(), Error> {
        for p in &c.pictures {
            self.queue_file(&row.id, p, true)?;
        }
        if let Some(v) = &c.voice {
            self.queue_file(&row.id, v, false)?;
        }
        // The page takes a link's title only when its own is the stand-in
        // (no words were typed): typed words are never replaced.
        let titled_by_link = c.words().is_empty();
        for url in c.all_links() {
            let stand_in = if titled_by_link { title.to_string() } else { String::new() };
            let item = LinkItem { url, stand_in };
            self.store().push_note_out(&row.id, "link", &json(&item))?;
        }
        Ok(())
    }

    /// Queues a copy of a file added to a page while Hearth could not be
    /// reached (the caller's own file stays the caller's).
    pub(crate) fn queue_copy(&self, page: &str, from: &Path, name: &str, picture: bool) -> Result<(), Error> {
        let staged = self.dir().join("notes-staging").join(format!("{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&staged).map_err(|e| Error::Internal(e.to_string()))?;
        let copy = staged.join("file");
        std::fs::copy(from, &copy).map_err(|e| Error::Internal(format!("{}: {e}", from.display())))?;
        let local = self.keep(&copy, "file")?;
        let _ = std::fs::remove_dir_all(&staged);
        self.store().push_note_out(page, "file", &json(&FileItem { local, name: name.to_string(), picture }))?;
        Ok(())
    }

    /// Whether files or links wait for a page.
    pub fn has_captures(&self, page: &str) -> Result<bool, Error> {
        Ok(self.store().note_outbox()?.iter().any(|o| o.page == page && !o.refused && is_capture(&o.kind)))
    }

    /// Moves a captured file into the core's folder and queues it.
    fn queue_file(&self, page: &str, from: &Path, picture: bool) -> Result<(), Error> {
        let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "capture".into());
        let local = self.keep(from, &name)?;
        self.store().push_note_out(page, "file", &json(&FileItem { local, name, picture }))?;
        Ok(())
    }

    /// A file in the core's folder for a capture, `name` kept (moved when
    /// on the same volume, else copied and the original removed).
    fn keep(&self, from: &Path, name: &str) -> Result<PathBuf, Error> {
        let dir = self.dir().join("notes-capture").join(format!("{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).map_err(|e| Error::Internal(e.to_string()))?;
        let to = dir.join(name);
        if std::fs::rename(from, &to).is_err() {
            std::fs::copy(from, &to).map_err(|e| Error::Internal(format!("{}: {e}", from.display())))?;
            let _ = std::fs::remove_file(from);
        }
        Ok(to)
    }

    /// Sends the captures' parts whose page is on Hearth, in order.
    /// Answers Offline when Hearth could not be reached (the rest waits).
    pub(crate) async fn send_captures(&self, api: &Client) -> Result<(), Error> {
        for o in self.store().note_outbox()? {
            if o.refused || !is_capture(&o.kind) {
                continue;
            }
            let mut page = o.page.clone();
            if page.starts_with("local-") {
                // A file added offline to a new note still open: the note
                // is made on Hearth now. Not open: its own send failed.
                let Some(s) = self.open_session(&page) else { continue };
                page = match s.on_hearth(api).await {
                    Ok(id) => id,
                    Err(e) if crate::passing(&e) => return Err(e),
                    Err(_) => continue,
                };
            }
            let r = match o.kind.as_str() {
                "file" => self.send_file(api, &page, &o.arg).await,
                _ => self.send_link(api, &page, &o.arg).await,
            };
            match r {
                Ok(()) | Err(Error::NotFound) | Err(Error::Api(ApiError::Api { status: 404, .. })) => {
                    self.store().remove_note_out(o.n)?
                }
                Err(Error::Api(ApiError::Offline)) => return Err(Error::Api(ApiError::Offline)),
                Err(Error::Api(e @ (ApiError::SignedOut | ApiError::Wiped | ApiError::UpdateRequired))) => {
                    return Err(e.into());
                }
                Err(e) => self.store().refuse_note_out(o.n, &e.to_string())?,
            }
        }
        Ok(())
    }

    /// Stores a captured file beside its page and adds its line. The file
    /// becomes the device's copy of the stored one (never fetched again).
    async fn send_file(&self, api: &Client, page: &str, arg: &str) -> Result<(), Error> {
        let item: FileItem = serde_json::from_str(arg).map_err(|e| Error::Internal(e.to_string()))?;
        if !item.local.exists() {
            return Err(Error::NotFound);
        }
        self.attach(api, page, &item.local, &item.name, item.picture).await?;
        if let Some(dir) = item.local.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(())
    }

    /// Reads a link's page: its title for the page (when it still has the
    /// stand-in one), its picture stored and added. A page that cannot be
    /// read leaves the link as it is.
    async fn send_link(&self, api: &Client, page: &str, arg: &str) -> Result<(), Error> {
        let item: LinkItem = serde_json::from_str(arg).map_err(|e| Error::Internal(e.to_string()))?;
        let web = self.web.get_or_init(link::client);
        let Ok(found) = link::preview(web, &item.url).await else { return Ok(()) };
        if let Some(title) = found.title.filter(|t| !t.is_empty()) {
            let (s, mine) = self.session_for(page)?;
            if !item.stand_in.is_empty() && s.title() == item.stand_in {
                s.set_title(&title);
            }
            self.done_with(api, s, mine).await?;
        }
        if let Some(image) = found.image {
            let staged = self.dir().join("notes-capture").join(format!("link-{:016x}", rand::random::<u64>()));
            std::fs::create_dir_all(&staged).map_err(|e| Error::Internal(e.to_string()))?;
            let got = link::fetch_picture(web, &image, &staged).await;
            if let Ok(file) = got {
                let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.attach(api, page, &file, &name, true).await?;
            }
            let _ = std::fs::remove_dir_all(&staged);
        }
        Ok(())
    }

    /// Stores `local` beside `page` as `name` and adds its line at the
    /// end; the file is linked into the device's copies of the page's
    /// files, so showing it never fetches it. `local` itself stays until
    /// the caller has taken the item off the outbox: moved here, a
    /// process ended before the page's change was kept (a share
    /// extension the system closes) found no file on the next try and
    /// dropped the picture as gone.
    async fn attach(&self, api: &Client, page: &str, local: &Path, name: &str, picture: bool) -> Result<(), Error> {
        let src = self.add_file(api, page, local, name).await?;
        self.put_line(api, page, local, name, picture, &src).await
    }

    /// Adds the line of a file stored as `src` at the page's end.
    pub(crate) async fn put_line(
        &self,
        api: &Client,
        page: &str,
        local: &Path,
        name: &str,
        picture: bool,
        src: &str,
    ) -> Result<(), Error> {
        let (s, mine) = self.session_for(page)?;
        let line = Line {
            kind: if picture { Kind::Image } else { Kind::Attachment },
            src: src.to_string(),
            name: if picture { String::new() } else { name.to_string() },
            ..Default::default()
        };
        s.append(vec![lines::block_of(&line)])?;
        let path = s.path();
        if !path.is_empty() {
            let cached = self.cached(&crate::sync::resolve_src(&path, src))?;
            if std::fs::hard_link(local, &cached).is_err() {
                let _ = std::fs::copy(local, &cached);
            }
        }
        self.done_with(api, s, mine).await
    }

    /// The page's session: the open one (an editor shows it, and takes
    /// the change), else one opened for this change. The flag says which.
    fn session_for(&self, page: &str) -> Result<(std::sync::Arc<crate::PageSession>, bool), Error> {
        match self.open_session(page) {
            Some(s) => Ok((s, false)),
            None => Ok((self.open(page)?, true)),
        }
    }

    /// A session opened for a change is closed and run to the end (the
    /// change sent and saved); an editor's own goes on.
    async fn done_with(&self, api: &Client, s: std::sync::Arc<crate::PageSession>, mine: bool) -> Result<(), Error> {
        if mine {
            // Closing keeps the page; a failed keep is the change's error,
            // not one to drop on the floor.
            s.close()?;
            s.run(api.clone(), None).await?;
        }
        Ok(())
    }

    /// A page's queued parts and their files go with it.
    pub(crate) fn drop_captures(&self, page: &str) -> Result<(), Error> {
        for o in self.store().note_outbox()? {
            if o.page != page || !is_capture(&o.kind) {
                continue;
            }
            if let Ok(item) = serde_json::from_str::<FileItem>(&o.arg)
                && let Some(dir) = item.local.parent()
            {
                let _ = std::fs::remove_dir_all(dir);
            }
            self.store().remove_note_out(o.n)?;
        }
        Ok(())
    }
}

/// A paragraph of runs.
fn paragraph(runs: Vec<Run>) -> Block {
    lines::block_of(&Line { kind: Kind::Paragraph, runs, ..Default::default() })
}

/// A run of plain text.
fn plain(text: &str) -> Run {
    Run { text: text.to_string(), ..Default::default() }
}

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

/// "2026-12-04 14.05": the date and time as scans' names write them.
fn stamp(ms: i64, offset_min: i32) -> String {
    let at = time::OffsetDateTime::from_unix_timestamp(ms.div_euclid(1000))
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
        .to_offset(time::UtcOffset::from_whole_seconds(offset_min * 60).unwrap_or(time::UtcOffset::UTC));
    format!("{:04}-{:02}-{:02} {:02}.{:02}", at.year(), u8::from(at.month()), at.day(), at.hour(), at.minute())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snippet_of;

    fn texts(blocks: &[Block]) -> Vec<String> {
        blocks.iter().map(Block::plain).collect()
    }

    #[test]
    fn the_first_typed_line_is_the_title() {
        let c = Capture { text: "\nCall the plumber\nTuesday morning\n\n".into(), ..Default::default() };
        let (title, blocks) = c.page();
        assert_eq!(title, "Call the plumber");
        assert_eq!(texts(&blocks), ["Tuesday morning"]);
    }

    #[test]
    fn a_typed_address_is_a_link_with_the_site_as_title_until_read() {
        let c = Capture { text: "https://example.org/a/b?c=1\n".into(), ..Default::default() };
        assert_eq!(c.all_links(), ["https://example.org/a/b?c=1"]);
        let (title, blocks) = c.page();
        assert_eq!(title, "example.org");
        let line = lines::line_of(&blocks[0]);
        assert_eq!(line.runs[0].link, "https://example.org/a/b?c=1");
    }

    #[test]
    fn links_given_and_typed_are_kept_once() {
        let c = Capture {
            text: "Read later\nhttps://example.org/x".into(),
            links: vec!["https://example.org/x".into(), "not a link".into()],
            ..Default::default()
        };
        assert_eq!(c.all_links(), ["https://example.org/x"]);
        assert_eq!(c.page().0, "Read later");
    }

    #[test]
    fn a_recording_or_pictures_are_titled_with_the_time() {
        let at = 1_764_857_100_000; // 2025-12-04 14:05 UTC
        let v =
            Capture { voice: Some("a.m4a".into()), transcript: "Buy milk".into(), now_ms: at, ..Default::default() };
        let (title, blocks) = v.page();
        assert_eq!(title, "Voice note 2025-12-04 14.05");
        assert_eq!(texts(&blocks), ["Buy milk"]);
        let p = Capture { pictures: vec!["x.jpg".into()], now_ms: at, utc_offset_min: 60, ..Default::default() };
        assert_eq!(p.page().0, "Photo 2025-12-04 15.05");
        assert!(Capture::default().is_empty());
        assert!(Capture { text: "  \n ".into(), ..Default::default() }.is_empty());
    }

    #[test]
    fn a_snippet_comes_from_the_body() {
        let c = Capture { text: "Title\nfirst\nsecond".into(), ..Default::default() };
        let (_, blocks) = c.page();
        let words: Vec<String> = blocks.iter().map(Block::plain).collect();
        assert_eq!(snippet_of(&words.join("\n")), "first second");
    }
}
