//! Notes on the device (migration 0005): notebooks and sections, the
//! pages' rows for the lists, opened pages' documents and co-editing
//! states, changes waiting for Hearth, pins and the words for search.
//! hearth-core-notes decides what goes in; this module only keeps it.

use super::{Error, Store};
use crate::note_tags::key;
use rusqlite::types::Value;
use rusqlite::{OptionalExtension, params};

/// A notebook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteBook {
    /// Hearth's id (its folder's).
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its colour, `#rrggbb` or empty.
    pub color: String,
    /// Its folder in the person's Files.
    pub path: String,
    /// Shared with the person by someone else.
    pub shared: bool,
    /// Who shared it.
    pub owner: String,
    /// The person may change it.
    pub can_edit: bool,
    /// Hearth marks it as the notebook holding the default folder.
    pub default: bool,
    /// A diary: one page a day, named by its date.
    pub diary: bool,
}

/// A section of a notebook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSection {
    /// Hearth's id (its folder's).
    pub id: i64,
    /// The notebook it is in.
    pub book: i64,
    /// Its name.
    pub name: String,
    /// Its colour.
    pub color: String,
    /// Hearth marks it as the default folder, Notes.
    pub default: bool,
}

/// A page as the lists show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotePageRow {
    /// Hearth's id, or `local-...` for one not on Hearth yet.
    pub id: String,
    /// The section it is in.
    pub section: i64,
    /// Its title.
    pub title: String,
    /// Its first words.
    pub snippet: String,
    /// Made, Unix milliseconds.
    pub created: i64,
    /// Last changed, Unix milliseconds.
    pub updated: i64,
    /// How deep under other pages (0: at the section's top).
    pub level: i64,
    /// Filed here from another section.
    pub placed: bool,
    /// The day it is, in a diary (`2026-12-23`); empty for no day's page
    /// and in every other notebook.
    pub day: String,
}

/// A month of a diary: `2026-12`, and its days that have a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteMonth {
    /// The month.
    pub month: String,
    /// The days' numbers, newest first.
    pub days: Vec<u32>,
}

/// A page's row with where it is, for the lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteListed {
    /// The page.
    pub page: NotePageRow,
    /// Its section's name.
    pub section_name: String,
    /// Its notebook's id and name.
    pub book: i64,
    /// Its notebook's name.
    pub book_name: String,
    /// Pinned on this device.
    pub pinned: bool,
}

/// An opened page as kept on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteBody {
    /// The page's id.
    pub id: String,
    /// The document as last agreed with Hearth (JSON).
    pub base_doc: String,
    /// The file's version then.
    pub etag: String,
    /// The page's file in the person's Files.
    pub path: String,
    /// The person may edit it.
    pub can_edit: bool,
    /// The state vector of Hearth's co-editing state then (empty: Hearth
    /// had none).
    pub base_sv: Vec<u8>,
    /// The highest update number that state held.
    pub yseq: i64,
    /// The device's whole co-editing state (base and its own edits).
    pub state: Vec<u8>,
    /// The state vector Hearth's relay already has.
    pub acked: Vec<u8>,
    /// Edits not yet saved into the page's file.
    pub dirty: bool,
    /// The title (its row's) was changed here and Hearth has not been told.
    pub title_dirty: bool,
    /// The request that makes the page on Hearth, as first sent (the
    /// core's JSON); empty before that and once Hearth has the page.
    pub ask: String,
}

/// A change to a page waiting for Hearth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteOut {
    /// Its place in the queue.
    pub n: i64,
    /// The page.
    pub page: String,
    /// `change` and `delete` (a page's), `file` and `link` (a capture's
    /// picture, recording or link, added to its page once on Hearth).
    pub kind: String,
    /// What it needs, as JSON (the core's).
    pub arg: String,
    /// Hearth refused it.
    pub refused: bool,
    /// Hearth's words.
    pub error: String,
}

const PAGE_COLS: &str = "p.id, p.section, p.title, p.snippet, p.created, p.updated, p.level, p.placed, p.day";

fn page_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<NotePageRow> {
    Ok(NotePageRow {
        id: r.get(0)?,
        section: r.get(1)?,
        title: r.get(2)?,
        snippet: r.get(3)?,
        created: r.get(4)?,
        updated: r.get(5)?,
        level: r.get(6)?,
        placed: r.get(7)?,
        day: r.get(8)?,
    })
}

/// Which pages a list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteScope {
    /// Every page of every notebook.
    All,
    /// A notebook's.
    Book(i64),
    /// A section's.
    Section(i64),
    /// A tag's, as last read from Hearth (note_tags.rs).
    Tag(String),
}

/// The pages of the tag whose key is the first argument.
const OF_TAG: &str = "p.id IN (SELECT id FROM note_tag_pages WHERE key = ?1)";

impl Store {
    /// Replaces the notebooks and sections with Hearth's list (pages of
    /// sections that are gone go too, except pages made on the device).
    pub fn put_note_tree(&self, books: &[NoteBook], sections: &[NoteSection]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM note_books", [])?;
        tx.execute("DELETE FROM note_sections", [])?;
        for (pos, b) in books.iter().enumerate() {
            tx.execute(
                "INSERT INTO note_books (id, name, color, path, shared, owner, can_edit, pos, is_default, is_diary) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![b.id, b.name, b.color, b.path, b.shared, b.owner, b.can_edit, pos as i64, b.default, b.diary],
            )?;
        }
        for (pos, s) in sections.iter().enumerate() {
            tx.execute(
                "INSERT INTO note_sections (id, book, name, color, pos, is_default) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![s.id, s.book, s.name, s.color, pos as i64, s.default],
            )?;
        }
        tx.execute(
            "DELETE FROM note_pages WHERE id NOT LIKE 'local-%' AND section NOT IN (SELECT id FROM note_sections)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The notebooks in Hearth's order.
    pub fn note_books(&self) -> Result<Vec<NoteBook>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT id, name, color, path, shared, owner, can_edit, is_default, is_diary FROM note_books ORDER BY pos",
        )?;
        let rows = st.query_map([], |r| {
            Ok(NoteBook {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                path: r.get(3)?,
                shared: r.get(4)?,
                owner: r.get(5)?,
                can_edit: r.get(6)?,
                default: r.get(7)?,
                diary: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The sections, notebook by notebook, in Hearth's order.
    pub fn note_sections(&self) -> Result<Vec<NoteSection>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT id, book, name, color, is_default FROM note_sections ORDER BY pos")?;
        let rows = st.query_map([], |r| {
            Ok(NoteSection { id: r.get(0)?, book: r.get(1)?, name: r.get(2)?, color: r.get(3)?, default: r.get(4)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Replaces a section's pages with Hearth's list. Pages made on the
    /// device and not on Hearth yet stay.
    pub fn put_note_pages(&self, section: i64, pages: &[NotePageRow]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM note_pages WHERE section = ?1 AND id NOT LIKE 'local-%'", params![section])?;
        for p in pages {
            put_page(&tx, p)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Adds or replaces one page's row.
    pub fn put_note_page(&self, p: &NotePageRow) -> Result<(), Error> {
        put_page(&self.conn(), p)?;
        Ok(())
    }

    /// One page's row with where it is.
    pub fn note_page(&self, id: &str) -> Result<Option<NoteListed>, Error> {
        let conn = self.conn();
        let sql = format!("{} WHERE p.id = ?1", listed_sql());
        Ok(conn.query_row(&sql, params![id], listed_of).optional()?)
    }

    /// A page of a list, newest first, pinned pages first: `limit` rows
    /// from `offset`.
    pub fn note_list(&self, scope: NoteScope, limit: i64, offset: i64) -> Result<Vec<NoteListed>, Error> {
        let conn = self.conn();
        let (filter, arg) = match scope {
            NoteScope::All => ("1 = ?1", Value::from(1)),
            NoteScope::Book(b) => ("s.book = ?1", Value::from(b)),
            NoteScope::Section(s) => ("p.section = ?1", Value::from(s)),
            NoteScope::Tag(t) => (OF_TAG, Value::from(key(&t))),
        };
        // Pinned pages are few: read first, then the rest by the index.
        let sql = format!(
            "{} WHERE {filter} ORDER BY (pin.id IS NULL), p.updated DESC, p.id LIMIT ?2 OFFSET ?3",
            listed_sql()
        );
        let mut st = conn.prepare_cached(&sql)?;
        let rows = st.query_map(params![arg, limit, offset], listed_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Whether a section is a diary's.
    pub fn note_section_is_diary(&self, section: i64) -> Result<bool, Error> {
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM note_sections s JOIN note_books b ON b.id = s.book \
             WHERE s.id = ?1 AND b.is_diary = 1)",
            params![section],
            |r| r.get(0),
        )?)
    }

    /// The page of a day in a diary's section: the one named by the date
    /// alone before one with words after it, those before one whose title
    /// is the date written out; never a day's subpage.
    pub fn note_day_page(&self, section: i64, day: &str) -> Result<Option<String>, Error> {
        Ok(self
            .conn()
            .query_row(
                "SELECT id FROM note_pages WHERE section = ?1 AND day = ?2 AND level = 0 \
                 ORDER BY (title <> ?2), (substr(title, 1, 10) <> ?2), title, id LIMIT 1",
                params![section, day],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// A diary's months that have a page, newest first, with their days.
    pub fn note_months(&self, section: i64) -> Result<Vec<NoteMonth>, Error> {
        let conn = self.conn();
        let mut st = conn
            .prepare_cached("SELECT DISTINCT day FROM note_pages WHERE section = ?1 AND day <> '' ORDER BY day DESC")?;
        let days = st.query_map(params![section], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        let mut out: Vec<NoteMonth> = Vec::new();
        for d in days {
            // "2026-12-23": the month, and the day's number.
            let (Some(month), Some(day)) = (d.get(..7), d.get(8..).and_then(|n| n.parse().ok())) else { continue };
            if out.last().is_none_or(|m| m.month != month) {
                out.push(NoteMonth { month: month.to_string(), days: Vec::new() });
            }
            if let Some(m) = out.last_mut() {
                m.days.push(day);
            }
        }
        Ok(out)
    }

    /// A month of a diary: its pages, newest day first, a day's own page
    /// before its subpages.
    pub fn note_month_pages(&self, section: i64, month: &str) -> Result<Vec<NoteListed>, Error> {
        self.diary_rows(
            "p.section = ?1 AND substr(p.day, 1, 7) = ?2",
            "p.day DESC, p.level, (p.title <> p.day), p.title, p.id",
            section,
            month,
        )
    }

    /// A diary's pages that are no day's, newest first.
    pub fn note_other_pages(&self, section: i64) -> Result<Vec<NoteListed>, Error> {
        self.diary_rows("p.section = ?1 AND p.day = ?2", "p.updated DESC, p.id", section, "")
    }

    fn diary_rows(&self, filter: &str, order: &str, section: i64, arg: &str) -> Result<Vec<NoteListed>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("{} WHERE {filter} ORDER BY {order}", listed_sql()))?;
        let rows = st.query_map(params![section, arg], listed_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// How many pages a list has.
    pub fn note_count(&self, scope: NoteScope) -> Result<i64, Error> {
        let conn = self.conn();
        Ok(match scope {
            NoteScope::All => conn.query_row("SELECT count(*) FROM note_pages", [], |r| r.get(0))?,
            NoteScope::Section(s) => {
                conn.query_row("SELECT count(*) FROM note_pages WHERE section = ?1", params![s], |r| r.get(0))?
            }
            NoteScope::Book(b) => conn.query_row(
                "SELECT count(*) FROM note_pages p JOIN note_sections s ON s.id = p.section WHERE s.book = ?1",
                params![b],
                |r| r.get(0),
            )?,
            NoteScope::Tag(t) => {
                conn.query_row(&format!("SELECT count(*) FROM note_pages p WHERE {OF_TAG}"), params![key(&t)], |r| {
                    r.get(0)
                })?
            }
        })
    }

    /// Removes a page from the device (its row, body, pin, words and tags).
    pub fn remove_note_page(&self, id: &str) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for t in ["note_pages", "note_bodies", "note_pins", "note_words", "note_tags", "note_tag_pages"] {
            tx.execute(&format!("DELETE FROM {t} WHERE id = ?1"), params![id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// A page made on the device got Hearth's id: every row follows. Where
    /// the device has rows of that page already (a day another device made
    /// first), those stay and the local page's go.
    pub fn rename_note_page(&self, from: &str, to: &str) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for t in ["note_pages", "note_bodies", "note_pins", "note_tags", "note_tag_pages"] {
            tx.execute(&format!("UPDATE OR IGNORE {t} SET id = ?2 WHERE id = ?1"), params![from, to])?;
            tx.execute(&format!("DELETE FROM {t} WHERE id = ?1"), params![from])?;
        }
        // The words' table has no key: the local page's replace the others.
        let words: bool =
            tx.query_row("SELECT EXISTS (SELECT 1 FROM note_words WHERE id = ?1)", params![from], |r| r.get(0))?;
        if words {
            tx.execute("DELETE FROM note_words WHERE id = ?1", params![to])?;
            tx.execute("UPDATE note_words SET id = ?2 WHERE id = ?1", params![from, to])?;
        }
        tx.execute("UPDATE note_outbox SET page = ?2 WHERE page = ?1", params![from, to])?;
        tx.commit()?;
        Ok(())
    }

    /// Pages of section `from` go into `to` (pages captured before the
    /// inbox existed, once Hearth made it). Answers how many moved.
    pub fn move_note_section_pages(&self, from: i64, to: i64) -> Result<usize, Error> {
        Ok(self.conn().execute("UPDATE note_pages SET section = ?2 WHERE section = ?1", params![from, to])?)
    }

    /// An opened page's body.
    pub fn note_body(&self, id: &str) -> Result<Option<NoteBody>, Error> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT id, base_doc, etag, path, can_edit, base_sv, yseq, state, acked, dirty, title_dirty, ask FROM note_bodies WHERE id = ?1",
                params![id],
                |r| {
                    Ok(NoteBody {
                        id: r.get(0)?,
                        base_doc: r.get(1)?,
                        etag: r.get(2)?,
                        path: r.get(3)?,
                        can_edit: r.get(4)?,
                        base_sv: r.get(5)?,
                        yseq: r.get(6)?,
                        state: r.get(7)?,
                        acked: r.get(8)?,
                        dirty: r.get(9)?,
                        title_dirty: r.get(10)?,
                        ask: r.get(11)?,
                    })
                },
            )
            .optional()?)
    }

    /// Keeps an opened page's body.
    pub fn put_note_body(&self, b: &NoteBody) -> Result<(), Error> {
        self.conn().execute(
            "INSERT OR REPLACE INTO note_bodies (id, base_doc, etag, path, can_edit, base_sv, yseq, state, acked, dirty, title_dirty, ask)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                b.id,
                b.base_doc,
                b.etag,
                b.path,
                b.can_edit,
                b.base_sv,
                b.yseq,
                b.state,
                b.acked,
                b.dirty,
                b.title_dirty,
                b.ask
            ],
        )?;
        Ok(())
    }

    /// The device's state after a local edit: kept at once, so a crash
    /// loses nothing typed.
    pub fn set_note_state(&self, id: &str, state: &[u8], dirty: bool) -> Result<(), Error> {
        self.conn()
            .execute("UPDATE note_bodies SET state = ?2, dirty = ?3 WHERE id = ?1", params![id, state, dirty])?;
        Ok(())
    }

    /// What Hearth's relay has now.
    pub fn set_note_acked(&self, id: &str, acked: &[u8]) -> Result<(), Error> {
        self.conn().execute("UPDATE note_bodies SET acked = ?2 WHERE id = ?1", params![id, acked])?;
        Ok(())
    }

    /// Pages with edits (or a title) Hearth has not saved.
    pub fn dirty_note_pages(&self) -> Result<Vec<String>, Error> {
        let conn = self.conn();
        let mut st =
            conn.prepare_cached("SELECT id FROM note_bodies WHERE dirty = 1 OR title_dirty = 1 ORDER BY id")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Queues a change for Hearth.
    pub fn push_note_out(&self, page: &str, kind: &str, arg: &str) -> Result<i64, Error> {
        let conn = self.conn();
        conn.execute("INSERT INTO note_outbox (page, kind, arg) VALUES (?1, ?2, ?3)", params![page, kind, arg])?;
        Ok(conn.last_insert_rowid())
    }

    /// The queued changes, oldest first (refused ones included).
    pub fn note_outbox(&self) -> Result<Vec<NoteOut>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT n, page, kind, arg, refused, error FROM note_outbox ORDER BY n")?;
        let rows = st.query_map([], |r| {
            Ok(NoteOut {
                n: r.get(0)?,
                page: r.get(1)?,
                kind: r.get(2)?,
                arg: r.get(3)?,
                refused: r.get(4)?,
                error: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// A queued change was sent.
    pub fn remove_note_out(&self, n: i64) -> Result<(), Error> {
        self.conn().execute("DELETE FROM note_outbox WHERE n = ?1", params![n])?;
        Ok(())
    }

    /// Hearth refused a queued change.
    pub fn refuse_note_out(&self, n: i64, error: &str) -> Result<(), Error> {
        self.conn().execute("UPDATE note_outbox SET refused = 1, error = ?2 WHERE n = ?1", params![n, error])?;
        Ok(())
    }

    /// A placeholder id for a notebook or section made on the device until
    /// Hearth makes it: negative (Hearth's are positive), below every
    /// placeholder in use.
    pub fn new_note_folder_id(&self) -> Result<i64, Error> {
        Ok(self.conn().query_row(
            "SELECT min(0, coalesce((SELECT min(id) FROM note_books), 0), coalesce((SELECT min(id) FROM note_sections), 0)) - 1",
            [],
            |r| r.get(0),
        )?)
    }

    /// Hearth made notebooks or sections made on the device, in one
    /// transaction (a crash leaves neither half): queued change `n` (the
    /// making) goes; each placeholder in `made` (placeholder, Hearth's id)
    /// becomes Hearth's id in the notebooks, the sections and the pages
    /// in them; `book_path` keeps a made notebook's folder; and the queued
    /// changes that named the placeholders are replaced by `rewritten`.
    pub fn note_folders_made(
        &self,
        n: i64,
        made: &[(i64, i64)],
        book_path: Option<(i64, &str)>,
        rewritten: &[NoteOut],
    ) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM note_outbox WHERE n = ?1", params![n])?;
        for (from, to) in made {
            tx.execute("UPDATE note_books SET id = ?2 WHERE id = ?1", params![from, to])?;
            tx.execute("UPDATE note_sections SET id = ?2 WHERE id = ?1", params![from, to])?;
            tx.execute("UPDATE note_sections SET book = ?2 WHERE book = ?1", params![from, to])?;
            tx.execute("UPDATE note_pages SET section = ?2 WHERE section = ?1", params![from, to])?;
        }
        if let Some((id, path)) = book_path {
            tx.execute("UPDATE note_books SET path = ?2 WHERE id = ?1", params![id, path])?;
        }
        for o in rewritten {
            tx.execute("UPDATE note_outbox SET page = ?2, arg = ?3 WHERE n = ?1", params![o.n, o.page, o.arg])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Moves every page of one section into another (a section Hearth
    /// would not make gives its pages made meanwhile to another). They are
    /// no diary's days there.
    pub fn move_note_pages(&self, from: i64, to: i64) -> Result<(), Error> {
        self.conn().execute("UPDATE note_pages SET section = ?2, day = '' WHERE section = ?1", params![from, to])?;
        Ok(())
    }

    /// Removes the pages of the given sections from the device, with
    /// their bodies, pins, words and tags (the sections were deleted).
    pub fn remove_note_pages_in(&self, sections: &[i64]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for s in sections {
            for t in ["note_bodies", "note_pins", "note_words", "note_tags", "note_tag_pages"] {
                tx.execute(
                    &format!("DELETE FROM {t} WHERE id IN (SELECT id FROM note_pages WHERE section = ?1)"),
                    params![s],
                )?;
            }
            tx.execute("DELETE FROM note_pages WHERE section = ?1", params![s])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Pins or unpins a page on this device.
    pub fn set_note_pin(&self, id: &str, on: bool) -> Result<(), Error> {
        let conn = self.conn();
        if on {
            conn.execute("INSERT OR IGNORE INTO note_pins (id) VALUES (?1)", params![id])?;
        } else {
            conn.execute("DELETE FROM note_pins WHERE id = ?1", params![id])?;
        }
        Ok(())
    }

    /// Keeps a page's words for search.
    pub fn set_note_words(&self, id: &str, title: &str, body: &str) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM note_words WHERE id = ?1", params![id])?;
        tx.execute("INSERT INTO note_words (id, title, body) VALUES (?1, ?2, ?3)", params![id, title, body])?;
        tx.commit()?;
        Ok(())
    }

    /// Pages whose title or words match every word of `query` (each a
    /// prefix), best first; titles count more than text. Pages never
    /// opened on the device match by title and first words alone.
    pub fn search_notes(&self, query: &str, limit: i64) -> Result<Vec<NoteListed>, Error> {
        let terms: Vec<String> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| format!("\"{}\"*", w.replace('"', "")))
            .collect();
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let fts = terms.join(" ");
        let conn = self.conn();
        // Opened pages through the index; the others by their row's title
        // and snippet (LIKE on each word), after them.
        let like: Vec<String> = query.split_whitespace().map(|w| format!("%{}%", w.replace(['%', '_'], ""))).collect();
        let mut where_like = String::new();
        for i in 0..like.len() {
            where_like.push_str(&format!(" AND (p.title LIKE ?{0} OR p.snippet LIKE ?{0})", i + 3));
        }
        let sql = format!(
            "SELECT * FROM (
               {listed} JOIN (SELECT id AS wid, bm25(note_words, 0.0, 4.0, 1.0) AS rank FROM note_words WHERE note_words MATCH ?1) w ON w.wid = p.id
               ORDER BY w.rank LIMIT ?2)
             UNION ALL
             SELECT * FROM (
               {listed} WHERE p.id NOT IN (SELECT id FROM note_words) {where_like}
               ORDER BY p.updated DESC LIMIT ?2)",
            listed = listed_sql(),
        );
        let mut st = conn.prepare(&sql)?;
        let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(fts), Box::new(limit)];
        for l in like {
            args.push(Box::new(l));
        }
        let rows = st.query_map(rusqlite::params_from_iter(args.iter().map(|a| a.as_ref())), listed_of)?;
        let mut out: Vec<NoteListed> = rows.collect::<Result<_, _>>()?;
        out.truncate(limit as usize);
        Ok(out)
    }
}

fn put_page(conn: &rusqlite::Connection, p: &NotePageRow) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT OR REPLACE INTO note_pages (id, section, title, snippet, created, updated, level, placed, day)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![p.id, p.section, p.title, p.snippet, p.created, p.updated, p.level, p.placed, p.day],
    )
}

/// The lists' query: a page's row, where it is and its pin.
fn listed_sql() -> String {
    format!(
        "SELECT {PAGE_COLS}, coalesce(s.name, ''), coalesce(s.book, 0), coalesce(b.name, ''), pin.id IS NOT NULL
         FROM note_pages p
         LEFT JOIN note_sections s ON s.id = p.section
         LEFT JOIN note_books b ON b.id = s.book
         LEFT JOIN note_pins pin ON pin.id = p.id"
    )
}

fn listed_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<NoteListed> {
    Ok(NoteListed {
        page: page_of(r)?,
        section_name: r.get(9)?,
        book: r.get(10)?,
        book_name: r.get(11)?,
        pinned: r.get(12)?,
    })
}
