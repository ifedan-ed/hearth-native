//! The Library and the reader on the device (migration 0007): the shelf
//! as Hearth listed it, the shelves, each opened file's reader state,
//! chapters' text and the place one is at. hearth-core-reader decides
//! what goes in; this module only keeps it.

use super::{Error, Store};
use rusqlite::{OptionalExtension, Row, params};

/// A file of the Library as the shelf shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ReaderItem {
    /// Hearth's file id.
    pub file_id: i64,
    /// The file's path in the person's tree.
    pub path: String,
    /// The file's name.
    pub name: String,
    /// The file's version.
    pub etag: String,
    /// The file's type.
    pub mime: String,
    /// Bytes.
    pub size: i64,
    /// `epub` or `pdf`.
    pub kind: String,
    /// The book's title (the file's name when it has none).
    pub title: String,
    /// The book's author, or empty.
    pub author: String,
    /// How far through, 0 to 100.
    pub percent: f64,
    /// First opened in the reader, Unix milliseconds.
    pub opened_at: i64,
    /// Last read on, Unix milliseconds (0: never).
    pub read_at: i64,
    /// How many highlights.
    pub marks: i64,
    /// The shelves it is on.
    pub shelves: Vec<i64>,
}

/// One of the person's shelves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderShelf {
    /// Hearth's id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// How many files are on it.
    pub files: i64,
}

/// Where one is in a file.
#[derive(Debug, Clone, PartialEq)]
pub struct ReaderPlace {
    /// Hearth's file id.
    pub file_id: i64,
    /// The reader's place as Hearth keeps it (JSON).
    pub position: String,
    /// How far through, 0 to 100.
    pub percent: f64,
    /// The book's title, sent along (Hearth names the item by it).
    pub title: String,
    /// When it was saved, Unix milliseconds.
    pub at: i64,
}

fn item_of(r: &Row<'_>) -> rusqlite::Result<ReaderItem> {
    let shelves: String = r.get(13)?;
    Ok(ReaderItem {
        file_id: r.get(0)?,
        path: r.get(1)?,
        name: r.get(2)?,
        etag: r.get(3)?,
        mime: r.get(4)?,
        size: r.get(5)?,
        kind: r.get(6)?,
        title: r.get(7)?,
        author: r.get(8)?,
        percent: r.get(9)?,
        opened_at: r.get(10)?,
        read_at: r.get(11)?,
        marks: r.get(12)?,
        shelves: shelves.split(',').filter_map(|s| s.parse().ok()).collect(),
    })
}

const ITEM_COLUMNS: &str =
    "file_id, path, name, etag, mime, size, kind, title, author, percent, opened_at, read_at, marks, shelves";

impl Store {
    /// Replaces the shelf with Hearth's list, in its order. Answers whether
    /// anything changed.
    pub fn reader_replace_items(&self, items: &[ReaderItem]) -> Result<bool, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let before = read_items(&tx)?;
        let known: bool =
            tx.query_row("SELECT EXISTS (SELECT 1 FROM settings WHERE name = 'reader.listed')", [], |r| r.get(0))?;
        tx.execute(
            "INSERT INTO settings (name, value) VALUES ('reader.listed', '1') ON CONFLICT (name) DO NOTHING",
            [],
        )?;
        let changed = !known || before != items;
        if changed {
            tx.execute("DELETE FROM reader_items", [])?;
            let mut ins = tx.prepare_cached(&format!(
                "INSERT INTO reader_items ({ITEM_COLUMNS}, pos) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"
            ))?;
            for (i, it) in items.iter().enumerate() {
                let shelves = it.shelves.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
                ins.execute(params![
                    it.file_id,
                    it.path,
                    it.name,
                    it.etag,
                    it.mime,
                    it.size,
                    it.kind,
                    it.title,
                    it.author,
                    it.percent,
                    it.opened_at,
                    it.read_at,
                    it.marks,
                    shelves,
                    i as i64
                ])?;
            }
            // Chapters, books and places of files no longer listed go.
            for table in ["reader_books", "reader_chapters"] {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE file_id NOT IN (SELECT file_id FROM reader_items)"),
                    [],
                )?;
            }
            tx.execute(
                "DELETE FROM reader_places WHERE pending = 0 AND file_id NOT IN (SELECT file_id FROM reader_items)",
                [],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Whether Hearth's Library was ever read on this device.
    pub fn reader_listed(&self) -> Result<bool, Error> {
        Ok(self.setting("reader.listed")?.is_some())
    }

    /// The shelf, in Hearth's order.
    pub fn reader_items(&self) -> Result<Vec<ReaderItem>, Error> {
        read_items(&self.conn())
    }

    /// One file of the shelf.
    pub fn reader_item(&self, file_id: i64) -> Result<Option<ReaderItem>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("SELECT {ITEM_COLUMNS} FROM reader_items WHERE file_id = ?1"))?;
        Ok(st.query_row([file_id], item_of).optional()?)
    }

    /// Puts one file on the shelf (opened on this device before Hearth's
    /// list says so), first in the order, or replaces its row.
    pub fn reader_put_item(&self, it: &ReaderItem) -> Result<(), Error> {
        let shelves = it.shelves.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let conn = self.conn();
        let pos: i64 = conn
            .query_row("SELECT pos FROM reader_items WHERE file_id = ?1", [it.file_id], |r| r.get(0))
            .optional()?
            .unwrap_or(-1 - conn.query_row("SELECT count(*) FROM reader_items", [], |r| r.get::<_, i64>(0))?);
        conn.execute(
            &format!(
                "INSERT OR REPLACE INTO reader_items ({ITEM_COLUMNS}, pos) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"
            ),
            params![
                it.file_id,
                it.path,
                it.name,
                it.etag,
                it.mime,
                it.size,
                it.kind,
                it.title,
                it.author,
                it.percent,
                it.opened_at,
                it.read_at,
                it.marks,
                shelves,
                pos
            ],
        )?;
        Ok(())
    }

    /// A file read on: its percent and when, on the shelf at once.
    pub fn reader_item_read(&self, file_id: i64, percent: f64, at: i64) -> Result<(), Error> {
        self.conn().execute(
            "UPDATE reader_items SET percent = ?2, read_at = ?3 WHERE file_id = ?1",
            params![file_id, percent, at],
        )?;
        Ok(())
    }

    /// A file put on a shelf or taken off it, on the shelf at once.
    pub fn reader_item_shelves(&self, file_id: i64, shelves: &[i64]) -> Result<(), Error> {
        let s = shelves.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        self.conn().execute("UPDATE reader_items SET shelves = ?2 WHERE file_id = ?1", params![file_id, s])?;
        Ok(())
    }

    /// Takes a file out of the Library on this device: its row, reader
    /// state, chapters and place.
    pub fn reader_forget(&self, file_id: i64) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for table in ["reader_items", "reader_books", "reader_chapters", "reader_places"] {
            tx.execute(&format!("DELETE FROM {table} WHERE file_id = ?1"), [file_id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Replaces the shelves with Hearth's list.
    pub fn reader_replace_shelves(&self, shelves: &[ReaderShelf]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM reader_shelves", [])?;
        {
            let mut ins =
                tx.prepare_cached("INSERT INTO reader_shelves (id, name, files, pos) VALUES (?1, ?2, ?3, ?4)")?;
            for (i, s) in shelves.iter().enumerate() {
                ins.execute(params![s.id, s.name, s.files, i as i64])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// The shelves, in Hearth's order.
    pub fn reader_shelves(&self) -> Result<Vec<ReaderShelf>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT id, name, files FROM reader_shelves ORDER BY pos")?;
        let rows = st.query_map([], |r| Ok(ReaderShelf { id: r.get(0)?, name: r.get(1)?, files: r.get(2)? }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Keeps Hearth's answer to opening a file, for its version `etag`.
    pub fn reader_put_book(&self, file_id: i64, etag: &str, opened: &str) -> Result<(), Error> {
        self.conn().execute(
            "INSERT OR REPLACE INTO reader_books (file_id, etag, opened) VALUES (?1, ?2, ?3)",
            params![file_id, etag, opened],
        )?;
        Ok(())
    }

    /// Hearth's last answer to opening a file: (its etag, the JSON).
    pub fn reader_book(&self, file_id: i64) -> Result<Option<(String, String)>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT etag, opened FROM reader_books WHERE file_id = ?1")?;
        Ok(st.query_row([file_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    /// Keeps a chapter's text for the file's version `etag`.
    pub fn reader_put_chapter(&self, file_id: i64, chapter: i64, etag: &str, text: &str) -> Result<(), Error> {
        self.conn().execute(
            "INSERT OR REPLACE INTO reader_chapters (file_id, chapter, etag, text) VALUES (?1, ?2, ?3, ?4)",
            params![file_id, chapter, etag, text],
        )?;
        Ok(())
    }

    /// A chapter's text, when kept for the file's version `etag`.
    pub fn reader_chapter(&self, file_id: i64, chapter: i64, etag: &str) -> Result<Option<String>, Error> {
        let conn = self.conn();
        let mut st =
            conn.prepare_cached("SELECT text FROM reader_chapters WHERE file_id = ?1 AND chapter = ?2 AND etag = ?3")?;
        Ok(st.query_row(params![file_id, chapter, etag], |r| r.get(0)).optional()?)
    }

    /// How many chapters of the file's version `etag` are kept.
    pub fn reader_chapters_kept(&self, file_id: i64, etag: &str) -> Result<i64, Error> {
        Ok(self.conn().query_row(
            "SELECT count(*) FROM reader_chapters WHERE file_id = ?1 AND etag = ?2",
            params![file_id, etag],
            |r| r.get(0),
        )?)
    }

    /// Saves where one is in a file; `pending` while Hearth has not got it.
    pub fn reader_put_place(&self, p: &ReaderPlace, pending: bool) -> Result<(), Error> {
        self.conn().execute(
            "INSERT OR REPLACE INTO reader_places (file_id, position, percent, title, at, pending) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![p.file_id, p.position, p.percent, p.title, p.at, pending],
        )?;
        Ok(())
    }

    /// Where one is in a file, as saved on this device.
    pub fn reader_place(&self, file_id: i64) -> Result<Option<ReaderPlace>, Error> {
        let conn = self.conn();
        let mut st =
            conn.prepare_cached("SELECT file_id, position, percent, title, at FROM reader_places WHERE file_id = ?1")?;
        Ok(st.query_row([file_id], place_of).optional()?)
    }

    /// The places Hearth has not got yet, oldest first.
    pub fn reader_places_pending(&self) -> Result<Vec<ReaderPlace>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT file_id, position, percent, title, at FROM reader_places WHERE pending = 1 ORDER BY at",
        )?;
        let rows = st.query_map([], place_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Hearth got the place saved at `at`; a later one stays pending.
    pub fn reader_place_sent(&self, file_id: i64, at: i64) -> Result<(), Error> {
        self.conn()
            .execute("UPDATE reader_places SET pending = 0 WHERE file_id = ?1 AND at = ?2", params![file_id, at])?;
        Ok(())
    }
}

fn place_of(r: &Row<'_>) -> rusqlite::Result<ReaderPlace> {
    Ok(ReaderPlace { file_id: r.get(0)?, position: r.get(1)?, percent: r.get(2)?, title: r.get(3)?, at: r.get(4)? })
}

fn read_items(conn: &rusqlite::Connection) -> Result<Vec<ReaderItem>, Error> {
    let mut st = conn.prepare_cached(&format!("SELECT {ITEM_COLUMNS} FROM reader_items ORDER BY pos"))?;
    let rows = st.query_map([], item_of)?;
    Ok(rows.collect::<Result<_, _>>()?)
}
