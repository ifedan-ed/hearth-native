//! Reading and writing the app's small JSON files whole: a write goes to
//! a temporary file beside the target, is flushed to disk, then renamed
//! over it, so a crash leaves the old file or the new one, never half.

use std::io::Write;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Why a saved file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum SavedError {
    /// The disk refused.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: String,
        /// The system's error.
        source: std::io::Error,
    },
    /// The file is not what this app writes.
    #[error("{path} cannot be read: {source}")]
    Format {
        /// The file.
        path: String,
        /// The parser's error.
        source: serde_json::Error,
    },
}

fn io(path: &Path, source: std::io::Error) -> SavedError {
    SavedError::Io { path: path.display().to_string(), source }
}

/// Reads `path`; `None` when there is no such file yet.
pub(crate) fn load<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, SavedError> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(path, e)),
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|source| SavedError::Format { path: path.display().to_string(), source })
}

/// Writes `value` to `path` whole, making its folder when needed.
pub(crate) fn save<T: Serialize>(path: &Path, value: &T) -> Result<(), SavedError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    }
    let text = serde_json::to_vec_pretty(value)
        .map_err(|source| SavedError::Format { path: path.display().to_string(), source })?;
    let temp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&temp).map_err(|e| io(&temp, e))?;
    file.write_all(&text).map_err(|e| io(&temp, e))?;
    file.sync_all().map_err(|e| io(&temp, e))?;
    drop(file);
    std::fs::rename(&temp, path).map_err(|e| io(path, e))
}
