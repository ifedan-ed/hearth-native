//! What the stand-in keeps across its own restarts, as Hearth does across
//! a deploy: with `--state DIR`, the sessions made and the chunked uploads
//! under way (their destination and chunks) are written to DIR and read
//! back at the next start, so a test can stop the stand-in in the middle
//! of an upload and start it again on the same address.
//!
//! Also the uploads' test knobs, outside the state's lock (a chunk's wait
//! must not hold up the chunks beside it): `POST /standin/slow`
//! `{"chunk_ms": N}` makes each chunk's answer wait N ms, and
//! `GET /standin/received` counts the chunks this process was sent.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

static DIR: OnceLock<PathBuf> = OnceLock::new();
static CHUNK_WAIT_MS: AtomicU64 = AtomicU64::new(0);
static CHUNKS_RECEIVED: AtomicU64 = AtomicU64::new(0);

/// A chunked upload under way: its destination and its chunks by number.
pub(crate) type Upload = (String, BTreeMap<i64, Vec<u8>>);

/// Keeps state in `dir` from now on (made if missing).
pub(crate) fn keep_in(dir: &Path) {
    std::fs::create_dir_all(dir.join("uploads")).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let _ = DIR.set(dir.to_path_buf());
}

/// The sessions kept by the last run (none without `--state`).
pub(crate) fn sessions() -> HashMap<String, String> {
    let Some(d) = DIR.get() else { return HashMap::new() };
    std::fs::read(d.join("sessions.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Writes the sessions (after one is made).
pub(crate) fn save_sessions(sessions: &HashMap<String, String>) {
    if let Some(d) = DIR.get() {
        let _ = std::fs::write(d.join("sessions.json"), serde_json::to_vec(sessions).unwrap_or_default());
    }
}

/// The uploads under way kept by the last run.
pub(crate) fn uploads() -> HashMap<String, Upload> {
    let Some(d) = DIR.get() else { return HashMap::new() };
    let mut out = HashMap::new();
    for e in std::fs::read_dir(d.join("uploads")).into_iter().flatten().flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        let Ok(dest) = std::fs::read_to_string(e.path().join("dest")) else { continue };
        let mut chunks = BTreeMap::new();
        for c in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
            if let Ok(n) = c.file_name().to_string_lossy().parse::<i64>()
                && let Ok(bytes) = std::fs::read(c.path())
            {
                chunks.insert(n, bytes);
            }
        }
        out.insert(id, (dest, chunks));
    }
    out
}

/// An upload started.
pub(crate) fn upload_started(id: &str, dest: &str) {
    if let Some(d) = upload_dir(id) {
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("dest"), dest);
    }
}

/// A chunk kept: written to a temporary name and renamed, as Hearth
/// writes a chunk whole or not at all.
pub(crate) fn chunk_kept(id: &str, n: i64, bytes: &[u8]) {
    if let Some(d) = upload_dir(id) {
        let tmp = d.join(format!(".{n}"));
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, d.join(n.to_string()));
        }
    }
}

/// An upload finished or dropped.
pub(crate) fn upload_ended(id: &str) {
    if let Some(d) = upload_dir(id) {
        let _ = std::fs::remove_dir_all(d);
    }
}

fn upload_dir(id: &str) -> Option<PathBuf> {
    // The ids the core makes; anything else is not written to disk.
    let safe = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    DIR.get().filter(|_| safe).map(|d| d.join("uploads").join(id))
}

/// Sets each chunk's wait (`POST /standin/slow`).
pub(crate) fn set_chunk_wait(ms: u64) {
    CHUNK_WAIT_MS.store(ms, Ordering::Relaxed);
}

/// A chunk arrived (`path` is a chunk's): counted, then waits as asked.
pub(crate) fn chunk_arrived() {
    CHUNKS_RECEIVED.fetch_add(1, Ordering::Relaxed);
    let ms = CHUNK_WAIT_MS.load(Ordering::Relaxed);
    if ms > 0 {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// The chunks this process was sent (`GET /standin/received`).
pub(crate) fn chunks_received() -> u64 {
    CHUNKS_RECEIVED.load(Ordering::Relaxed)
}
