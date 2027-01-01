//! A page's files (a picture, an attachment, a scan): kept on the device
//! first, then stored beside the page in its notebook's `_resources`, as
//! Hearth's own notes-page-file does, through Files' upload calls. Those
//! take a file in parts, so on a slow line a photo cut off half way goes
//! on where it stopped, now or after the app was started anew.
//!
//! The name it is stored under is chosen once, with a random beginning:
//! sent again after an answer was lost, Hearth says the file is there, and
//! it is there once.

use crate::capture::{self, FileItem};
use crate::sync::Notes;
use crate::{Error, passing};
use hearth_core_api::{Client, Error as ApiError, types};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// How much of a file goes in one request: small enough that a slow line
/// gets one through before the phone is put away.
const PART: u64 = 1 << 20;

/// The folder of a notebook its pages' files are in.
const RESOURCES: &str = "_resources";

/// The queue's files in the hands of an open page ([`Notes::keep_file`]):
/// the queue's own sending leaves them to it.
#[derive(Default)]
pub(crate) struct Adding {
    /// Kept for an open page, not being sent yet.
    kept: HashSet<i64>,
    /// Being sent, by the page or by the queue.
    sending: HashSet<i64>,
}

/// A file being sent, until this is dropped: by one sender at a time.
pub(crate) struct Busy<'a>(&'a Notes, i64);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.adding.lock().unwrap_or_else(|e| e.into_inner()).sending.remove(&self.1);
    }
}

impl Notes {
    /// Keeps a copy of a file the person chose for a page (the caller's
    /// own file stays the caller's): from here on it reaches the page,
    /// whatever happens to the app. Answers its number, to be sent with
    /// [`Notes::add_file`]; a page left before that sends it from the
    /// queue, as a capture's.
    pub fn keep_file(&self, page: &str, local: &Path, name: &str, picture: bool) -> Result<i64, Error> {
        let open = self.open_session(page);
        let id = open.as_ref().map_or_else(|| page.to_string(), |s| s.id());
        let n = {
            // Marked before the queue's sending can see it.
            let mut adding = self.adding.lock().unwrap_or_else(|e| e.into_inner());
            let n = self.queue_copy(&id, local, name, picture)?;
            adding.kept.insert(n);
            n
        };
        if let Some(s) = &open {
            // An empty new note is kept too, for the file.
            s.persist()?;
        }
        Ok(n)
    }

    /// Stores a kept file beside its page, which is made on Hearth first
    /// when it is not there yet. Answers what the line put in at the caret
    /// points at. None: the core puts the line in itself, at the page's
    /// end, later when Hearth cannot be reached or cannot answer now (the
    /// file waits), or at once when the page was left meanwhile.
    pub async fn add_file(&self, api: &Client, n: i64) -> Result<Option<String>, Error> {
        let Some(_busy) = self.take(n, None) else { return Ok(None) };
        let Some(o) = self.store().note_outbox()?.into_iter().find(|o| o.n == n && !o.refused) else {
            // Sent from the queue already.
            return Ok(None);
        };
        let item = FileItem::read(&o.arg)?;
        let open = self.open_session(&o.page);
        let sent = async {
            let id = match &open {
                Some(s) => s.on_hearth(api).await?,
                None if o.page.starts_with("local-") => return Err(Error::NotOnHearth),
                None => o.page.clone(),
            };
            Ok((self.store_file(api, &id, &item).await?, id))
        }
        .await;
        match sent {
            Ok((src, id)) if open.as_ref().is_none_or(|s| s.is_closed()) => {
                match self.put_line(api, &id, &item, &src).await {
                    Err(e) if passing(&e) => {}
                    r => {
                        r?;
                        self.file_done(n, &item)?;
                    }
                }
                Ok(None)
            }
            Ok((src, id)) => {
                self.keep_copy(&id, &self.kept(&item), &src)?;
                self.file_done(n, &item)?;
                Ok(Some(src))
            }
            Err(e) if passing(&e) || matches!(e, Error::NotOnHearth) => Ok(None),
            Err(e @ Error::Api(ApiError::SignedOut | ApiError::Wiped | ApiError::UpdateRequired)) => Err(e),
            // The page is gone, and its waiting files with it.
            Err(e @ (Error::NotFound | Error::Api(ApiError::Api { status: 404, .. }))) => {
                self.file_done(n, &item)?;
                Err(e)
            }
            // Refused (no room, read only): said, not tried again, and
            // the file stays on the device.
            Err(e) => {
                self.store().refuse_note_out(n, &e.to_string())?;
                Err(e)
            }
        }
    }

    /// Takes the queue's item `n` to send it, unless another is sending
    /// it. `page`: asked by the queue's own sending, which leaves a file
    /// kept for a page still open to that page.
    pub(crate) fn take(&self, n: i64, page: Option<&str>) -> Option<Busy<'_>> {
        let open = page.is_some_and(|p| self.open_session(p).is_some());
        let mut adding = self.adding.lock().unwrap_or_else(|e| e.into_inner());
        if adding.sending.contains(&n) || (open && adding.kept.contains(&n)) {
            return None;
        }
        adding.kept.remove(&n);
        adding.sending.insert(n);
        Some(Busy(self, n))
    }

    /// A waiting file is with its page (or refused, the person told): it
    /// leaves the queue and the device's folder of waiting files.
    pub(crate) fn file_done(&self, n: i64, item: &FileItem) -> Result<(), Error> {
        self.store().remove_note_out(n)?;
        if let Some(dir) = self.kept(item).parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(())
    }

    /// Stores a waiting file beside `page`. Answers what the page's line
    /// points at.
    pub(crate) async fn store_file(&self, api: &Client, page: &str, item: &FileItem) -> Result<String, Error> {
        let local = self.kept(item);
        let len = std::fs::metadata(&local).map_err(|_| Error::NotFound)?.len();
        let path = match self.open_session(page).map(|s| s.path()).filter(|p| !p.is_empty()) {
            Some(p) => p,
            None => api.notes_page(page).await?.path,
        };
        let notebook = path.rsplitn(3, '/').nth(2).unwrap_or("");
        let dir = format!("{notebook}/{RESOURCES}");
        // Hearth's upload calls do not make the folder: a notebook that
        // never had a file has none.
        there(api.files_mkdir(&types::MkdirBodyBody { path: dir.clone(), e2ee: None }).await.err())?;
        let dest = format!("{dir}/{}", item.stored);
        if len <= PART {
            let req = api.files_upload_request(Some(&dest), None, None, Some(false), None);
            there(api.send_file(&req, &local, 0, len).await?.refusal())?;
        } else {
            send_parts(api, &dest, &item.stored, &local, len).await?;
        }
        Ok(format!("../{RESOURCES}/{}", item.stored))
    }

    /// The device's copy of a page's file, so showing it never fetches it.
    pub(crate) fn keep_copy(&self, page: &str, local: &Path, src: &str) -> Result<(), Error> {
        let path = self.open_session(page).map(|s| s.path()).unwrap_or_default();
        if !path.is_empty() {
            let cached = self.cached(&crate::sync::resolve_src(&path, src))?;
            if std::fs::hard_link(local, &cached).is_err() {
                let _ = std::fs::copy(local, &cached);
            }
        }
        Ok(())
    }

    /// Whether files or links wait for a page.
    pub fn has_captures(&self, page: &str) -> Result<bool, Error> {
        Ok(self.store().note_outbox()?.iter().any(|o| o.page == page && !o.refused && capture::is_capture(&o.kind)))
    }
}

/// Files' answer to a folder made or a file stored: there already is as
/// good (a file under the name chosen for it was stored by a try whose
/// answer was lost). A place not found is tried again later, by the path
/// the page has then: it says nothing of the page, whose own 404 drops
/// what waits for it.
fn there(refused: Option<ApiError>) -> Result<(), Error> {
    match refused {
        Some(ApiError::Api { code, .. }) if code == "exists" => Ok(()),
        Some(ApiError::Api { status: 404, .. }) => Err(ApiError::Offline.into()),
        Some(e) => Err(e.into()),
        None => Ok(()),
    }
}

/// Sends a file of `len` bytes to `dest` in parts, as the upload `id`:
/// those Hearth has from an earlier try are not sent again.
async fn send_parts(api: &Client, dest: &str, id: &str, local: &Path, len: u64) -> Result<(), Error> {
    // An upload's id takes letters, digits and dashes.
    let id = format!("note-{}", id.split('-').next().unwrap_or_default());
    let size = len as i64;
    let have: HashMap<i64, i64> = match api.uploads_status(&id).await {
        Ok(up) => up.chunks.into_iter().map(|c| (c.n, c.size)).collect(),
        Err(ApiError::Api { status: 404, .. }) => {
            let start = types::UploadStartBody { id: id.clone(), path: dest.into(), size };
            there(api.uploads_start(None, &start).await.err())?;
            HashMap::new()
        }
        Err(e) => return Err(e.into()),
    };
    for n in 1..=len.div_ceil(PART) {
        let at = (n - 1) * PART;
        let part = PART.min(len - at);
        if have.get(&(n as i64)) == Some(&(part as i64)) {
            continue;
        }
        let a = api.send_file(&api.uploads_chunk_request(&id, n as i64, None), local, at, part).await?;
        if a.status == 404 {
            // Hearth dropped the upload meanwhile: the next try starts it
            // again.
            return Err(ApiError::Offline.into());
        }
        if let Some(e) = a.refusal() {
            return Err(e.into());
        }
    }
    let body = types::UploadFinishBody { path: Some(dest.into()), size, mtime: None, overwrite: Some(false) };
    there(api.uploads_finish(&id, None, &body).await.err())
}

/// The name a file is stored under: a random beginning, so two pages'
/// "image.png" never meet, and its own name made plain, as Hearth names
/// the files it stores for a page.
pub(crate) fn stored_name(name: &str) -> String {
    format!("{:016x}-{}", rand::random::<u64>(), plain_name(name))
}

/// A file's own name without what a path or a shell would trip over.
pub(crate) fn plain_name(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    let from = plain.chars().count().saturating_sub(80);
    let plain: String = plain.chars().skip(from).collect();
    let plain = plain.trim_start_matches('.');
    if plain.is_empty() { "file" } else { plain }.to_string()
}

#[cfg(test)]
mod tests {
    use super::stored_name;

    #[test]
    fn a_stored_name_is_plain_and_its_own() {
        let name = |n: &str| stored_name(n).split_once('-').unwrap().1.to_string();
        assert_eq!(name("Photo 2026-12-31 07.34.13.jpeg"), "Photo-2026-12-31-07.34.13.jpeg");
        assert_eq!(name("a/b:c?.png"), "a_b_c_.png");
        assert_eq!(name("..."), "file");
        assert_eq!(name(&format!("{}.pdf", "x".repeat(200))).len(), 80);
        assert_ne!(stored_name("a"), stored_name("a"));
    }
}
