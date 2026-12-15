//! Office's part of Files: a new document made by Hearth in a folder
//! (Hearth's `POST /office/new`, the web's New document), the shared
//! templates New offers, and a free name for a file brought in from
//! another app (Hearth's own rule for new documents: "Name (2).docx").
//!
//! Opening a document in the editor is the app's (Hearth's web page for
//! `/office/<id>`); the core only makes the file and keeps it in the
//! cache, so the folder shows it at once.

use crate::{Error, Files, entry, normal};
use hearth_core_api::{Client, Error as ApiError, types};
use hearth_core_store::{Entry, join};

/// The kinds of document New makes (Hearth's NewDocument.kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfficeKind {
    /// A text document (docx or odt).
    Document,
    /// A spreadsheet (xlsx or ods).
    Spreadsheet,
    /// A presentation (pptx or odp).
    Presentation,
}

impl OfficeKind {
    /// Hearth's word for the kind.
    pub fn as_str(self) -> &'static str {
        match self {
            OfficeKind::Document => "document",
            OfficeKind::Spreadsheet => "spreadsheet",
            OfficeKind::Presentation => "presentation",
        }
    }

    /// The extension a blank file of this kind gets in `format` (`ooxml`
    /// or `odf`, the admins' setting), as Hearth names it
    /// (internal/office, kindExt); None for a format Hearth does not have.
    pub fn extension(self, format: &str) -> Option<&'static str> {
        Some(match (self, format) {
            (OfficeKind::Document, "ooxml") => "docx",
            (OfficeKind::Spreadsheet, "ooxml") => "xlsx",
            (OfficeKind::Presentation, "ooxml") => "pptx",
            (OfficeKind::Document, "odf") => "odt",
            (OfficeKind::Spreadsheet, "odf") => "ods",
            (OfficeKind::Presentation, "odf") => "odp",
            _ => return None,
        })
    }
}

/// A shared template, as New offers it.
#[derive(Debug, Clone, PartialEq)]
pub struct OfficeTemplate {
    /// Hearth's id, sent with the new document.
    pub id: i64,
    /// The kind it starts.
    pub kind: String,
    /// Its name.
    pub name: String,
    /// The extension a document made from it gets.
    pub ext: String,
}

/// The most "Name (n)" candidates tried for a free name, as Hearth's own
/// FreeName (internal/files) tries.
const FREE_NAME_TRIES: u32 = 1000;

impl Files {
    /// Makes a new document `name` of `kind` in `dir` on Hearth (blank, or
    /// from the shared template `template`) and keeps it in the cache.
    /// Hearth adds the extension and picks a free name; the answer is the
    /// file as made. Needs Hearth: a new document is never queued, as it
    /// opens in the editor straight away.
    pub async fn office_new(
        &self,
        api: &Client,
        dir: &str,
        kind: OfficeKind,
        name: &str,
        template: Option<i64>,
    ) -> Result<Entry, Error> {
        let body = types::NewDocument {
            folder: normal(dir),
            kind: kind.as_str().into(),
            name: name.trim().into(),
            template_id: template,
        };
        let e = entry(&api.office_new(&body).await?);
        self.store.put_entry(&e)?;
        Ok(e)
    }

    /// The shared templates New offers, from Hearth.
    pub async fn office_templates(&self, api: &Client) -> Result<Vec<OfficeTemplate>, Error> {
        Ok(api
            .office_templates()
            .await?
            .templates
            .into_iter()
            .map(|t| OfficeTemplate { id: t.id, kind: t.kind, name: t.name, ext: t.ext })
            .collect())
    }

    /// A name for a new file in `dir` that no file there has: `name`
    /// itself, else "Base (2).ext", "Base (3).ext", ... (Hearth's rule
    /// for new documents). The folder is listed from Hearth first, so the
    /// names are Hearth's, not an old copy's.
    pub async fn free_name(&self, api: &Client, dir: &str, name: &str) -> Result<String, Error> {
        let dir = normal(dir);
        self.refresh(api, &dir).await?;
        let (base, ext) = match name.rfind('.') {
            Some(i) if i > 0 => (&name[..i], &name[i..]),
            _ => (name, ""),
        };
        let mut candidate = name.to_string();
        for n in 2..FREE_NAME_TRIES {
            if self.store.entry(&join(&dir, &candidate))?.is_none() {
                return Ok(candidate);
            }
            candidate = format!("{base} ({n}){ext}");
        }
        Err(Error::Api(ApiError::Api {
            status: 409,
            code: "exists".into(),
            message: "No free name in this folder".into(),
        }))
    }
}
