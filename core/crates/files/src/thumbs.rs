//! Thumbnails in the size the app draws, kept on the device by the file's
//! id, etag and size, so a list scrolls from disk and a changed file gets
//! a new picture.

use super::{Error, Files, normal};
use hearth_core_api::Client;
use hearth_core_store::Entry;
use std::collections::HashMap;
use std::path::PathBuf;

impl Files {
    /// The thumbnail of `path` at `px` (its longer side, in pixels), from
    /// the device or Hearth. None: Hearth has no preview of it.
    pub async fn thumbnail(&self, api: &Client, path: &str, px: u32) -> Result<Option<PathBuf>, Error> {
        let path = normal(path);
        let e = self.pictured(&path)?.ok_or(Error::NotCached)?;
        if !e.has_preview {
            return Ok(None);
        }
        let px = px.clamp(16, 4096);
        let dir = self.dir.join("thumbs");
        let name = format!("{}{px}", stem(&e));
        let file = dir.join(&name);
        if file.exists() {
            return Ok(Some(file));
        }
        std::fs::create_dir_all(&dir).map_err(|x| hearth_core_transfers::Error::Local(x.to_string()))?;
        let req = api.files_preview_request(Some(&path), Some(px as i64), Some(px as i64), None);
        let part = dir.join(format!("{name}.part"));
        let a = api.fetch_to(&req, &part).await?;
        if a.status == 404 {
            let _ = std::fs::remove_file(&part);
            return Ok(None);
        }
        if let Some(e) = a.refusal() {
            let _ = std::fs::remove_file(&part);
            return Err(e.into());
        }
        std::fs::rename(&part, &file).map_err(|x| hearth_core_transfers::Error::Local(x.to_string()))?;
        // Pictures of older versions of this file, at this size, go.
        let (prefix, suffix) = (format!("{}-", e.id), format!("-{px}"));
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let n = f.file_name().to_string_lossy().to_string();
            if n != name && n.starts_with(&prefix) && n.ends_with(&suffix) {
                let _ = std::fs::remove_file(f.path());
            }
        }
        Ok(Some(file))
    }

    /// The thumbnails already on the device for `paths`, one answer each
    /// in their order: the largest kept of the file as it is now (its
    /// id and etag), or None. Hearth is never asked: this is for the
    /// system's search index, which shows a picture only where a list
    /// has already fetched one. The folder of thumbnails is read once
    /// for all of them.
    pub fn thumbnails_kept(&self, paths: &[String]) -> Result<Vec<Option<PathBuf>>, Error> {
        let dir = self.dir.join("thumbs");
        // Each kept picture by its name without the size, with its size.
        let mut kept: HashMap<String, u32> = HashMap::new();
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let n = f.file_name().to_string_lossy().to_string();
            let Some((stem, px)) = n.rsplit_once('-') else { continue };
            let Ok(px) = px.parse::<u32>() else { continue };
            let largest = kept.entry(format!("{stem}-")).or_insert(px);
            *largest = (*largest).max(px);
        }
        paths
            .iter()
            .map(|p| {
                let Some(e) = self.pictured(&normal(p))? else { return Ok(None) };
                let stem = stem(&e);
                Ok(kept.get(&stem).map(|px| dir.join(format!("{stem}{px}"))))
            })
            .collect()
    }

    /// The entry a thumbnail is of: the folder's row, or a list's (a
    /// photo on Home's Recent whose folder was never opened had no
    /// picture: build 14).
    fn pictured(&self, path: &str) -> Result<Option<Entry>, Error> {
        match self.store.entry(path)? {
            Some(e) => Ok(Some(e)),
            None => Ok(self.store.listed_entry(path)?),
        }
    }
}

/// A thumbnail's file name without its size: the file's id and etag, so
/// a changed file gets a new picture.
fn stem(e: &Entry) -> String {
    format!("{}-{}-", e.id, short(&e.etag))
}

/// An etag as a short file-name part.
fn short(etag: &str) -> String {
    etag.chars().filter(|c| c.is_ascii_alphanumeric()).take(24).collect()
}
