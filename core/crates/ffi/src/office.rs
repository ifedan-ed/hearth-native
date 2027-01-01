//! The Office part of the interface (and Typst's, which is made the
//! same way): New's documents (Hearth makes them
//! in a folder, blank or from a shared template), the templates, and an
//! office document handed over by another app ("Open in Hearth" on
//! iPhone and iPad, Android's open and share) brought into Hearth so it
//! opens in the editor. The apps open the result as Hearth's
//! `/office/<id>` page; the editor saves to that file on Hearth.

use super::files::{FileEntry, row};
use super::{CoreError, Hearth};
use hearth_core_files::{self as files, OfficeKind as Kind, OfficeTemplate as Template};
use hearth_core_store::TransferState;
use hearth_core_transfers::Resolution;
use std::time::Duration;

/// Where a new Typst document starts from (the web's New Typst document).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TypstTemplate {
    /// A title on an A4 page.
    Blank,
    /// A letter.
    Letter,
    /// A report.
    Report,
    /// A CV.
    Cv,
}

impl From<TypstTemplate> for files::TypstTemplate {
    fn from(t: TypstTemplate) -> Self {
        match t {
            TypstTemplate::Blank => files::TypstTemplate::Blank,
            TypstTemplate::Letter => files::TypstTemplate::Letter,
            TypstTemplate::Report => files::TypstTemplate::Report,
            TypstTemplate::Cv => files::TypstTemplate::Cv,
        }
    }
}

/// A staged file's unique part: the clock's nanoseconds.
fn now_nanos() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default()
}

/// The kinds of document New makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum OfficeKind {
    /// A text document.
    Document,
    /// A spreadsheet.
    Spreadsheet,
    /// A presentation.
    Presentation,
}

impl From<OfficeKind> for Kind {
    fn from(k: OfficeKind) -> Self {
        match k {
            OfficeKind::Document => Kind::Document,
            OfficeKind::Spreadsheet => Kind::Spreadsheet,
            OfficeKind::Presentation => Kind::Presentation,
        }
    }
}

/// A shared template New offers beside Blank.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OfficeTemplate {
    /// Hearth's id.
    pub id: i64,
    /// The kind it starts.
    pub kind: OfficeKind,
    /// Its name.
    pub name: String,
    /// The extension a document made from it gets.
    pub ext: String,
}

/// How long one round of sending a brought-in file runs before its state
/// is read again.
const IMPORT_ROUND: Duration = Duration::from_secs(30);

/// How long a brought-in file is waited for in all; past it the upload is
/// left to the background transfers (it goes on; the app says Offline).
const IMPORT_WAIT: Duration = Duration::from_secs(600);

/// The pause before its state is read again while another sender of this
/// process (the app's own transfer loop) holds the upload, or it waits to
/// be tried again.
const IMPORT_PAUSE: Duration = Duration::from_millis(300);

/// The extension a new document of `kind` gets in `format` (`ooxml` or
/// `odf`: Account.office.format), for New's name field; None for a format
/// Hearth does not have.
#[uniffi::export]
pub fn office_extension(kind: OfficeKind, format: String) -> Option<String> {
    Kind::from(kind).extension(&format).map(str::to_string)
}

#[uniffi::export(async_runtime = "tokio")]
impl Hearth {
    /// The shared templates New offers (all kinds; the app shows a kind's).
    /// A template of a kind this build does not know is left out.
    pub async fn office_templates(&self) -> Result<Vec<OfficeTemplate>, CoreError> {
        let f = self.files()?;
        let r = f.office_templates(&self.session.api()).await.map_err(CoreError::from);
        Ok(self.signed_out_check(r)?.into_iter().filter_map(template).collect())
    }

    /// Makes a new document `name` of `kind` in `dir` (blank in the admins'
    /// format, or from `template`): Hearth adds the extension and picks a
    /// free name. The folder hears of it; the app then opens it in Office.
    pub async fn office_new(
        &self,
        dir: String,
        kind: OfficeKind,
        name: String,
        template: Option<i64>,
    ) -> Result<FileEntry, CoreError> {
        let f = self.files()?;
        let r = f.office_new(&self.session.api(), &dir, kind.into(), &name, template).await.map_err(CoreError::from);
        let e = self.signed_out_check(r)?;
        self.observer.folder_changed(e.parent.clone());
        row(&f, e)
    }

    /// Brings a document another app handed over into Hearth: `local` (a
    /// file in the staging folder, handed over: it goes when sent) is
    /// uploaded into `dir` as `name`, or "Name (2).ext" when that is taken
    /// (never over a file already there), and sent now. Answers the file
    /// as Hearth has it, for the editor. Hearth unreachable at the start:
    /// Offline, nothing queued and `local` removed (the editor needs
    /// Hearth; the person opens it again). Unreachable midway: Offline,
    /// and the upload goes on in the background.
    pub async fn office_import(&self, local: String, dir: String, name: String) -> Result<FileEntry, CoreError> {
        let f = self.files()?;
        let r = f.free_name(&self.session.api(), &dir, &name).await.map_err(CoreError::from);
        let name = match self.signed_out_check(r) {
            Ok(n) => n,
            Err(e) => {
                let _ = std::fs::remove_file(&local);
                return Err(e);
            }
        };
        self.send_now(local, dir, name).await
    }

    /// Makes a new Typst document `name` (".typ" added) in `dir` from
    /// `template`, under a free name, sent now (as the web's New Typst
    /// document); the app then opens it in the Typst editor.
    pub async fn typst_new(&self, dir: String, name: String, template: TypstTemplate) -> Result<FileEntry, CoreError> {
        let f = self.files()?;
        let file = files::typst_file_name(&name);
        let r = f.free_name(&self.session.api(), &dir, &file).await.map_err(CoreError::from);
        let file = self.signed_out_check(r)?;
        let staging = f.transfers().staging()?;
        let local = staging.join(format!("{}-{file}", now_nanos()));
        std::fs::write(&local, files::TypstTemplate::from(template).text())
            .map_err(|e| CoreError::Internal { message: e.to_string() })?;
        let e = self.send_now(local.display().to_string(), dir, file).await?;
        self.observer.folder_changed(e.parent.clone());
        Ok(e)
    }
}

impl Hearth {
    /// Uploads `local` (staged, handed over) into `dir` as `name` (a free
    /// name already) and sends it now; the file as Hearth has it.
    async fn send_now(&self, local: String, dir: String, name: String) -> Result<FileEntry, CoreError> {
        let f = self.files()?;
        let id = self.upload(local, true, dir, name, false)?;
        let started = std::time::Instant::now();
        while started.elapsed() < IMPORT_WAIT {
            let run = self.run_transfers(IMPORT_ROUND.as_millis() as u64, Some(vec![id])).await?;
            let t = f.store().transfer(id)?.ok_or(CoreError::Internal { message: "the upload is gone".into() })?;
            match t.state {
                TransferState::Done => {
                    let e = f.entry(&t.remote)?.ok_or(CoreError::Internal { message: "not on this device".into() })?;
                    return row(&f, e);
                }
                // Taken meanwhile (another device): beside it, never over it.
                TransferState::Conflict => f.transfers().resolve(id, Resolution::KeepBoth)?,
                TransferState::Failed => return Err(CoreError::Internal { message: t.error }),
                TransferState::Cancelled => {
                    return Err(CoreError::Internal { message: "the upload was stopped".into() });
                }
                // Hearth out of reach: the upload goes on in the background.
                TransferState::Queued if run.offline => return Err(CoreError::Offline),
                // Under way, or held by the app's own transfer loop.
                TransferState::Queued if run.more => {}
                TransferState::Queued => tokio::time::sleep(IMPORT_PAUSE).await,
            }
        }
        Err(CoreError::Offline)
    }
}

/// A template as the app gets it; None for a kind this build does not know.
fn template(t: Template) -> Option<OfficeTemplate> {
    let kind = match t.kind.as_str() {
        "document" => OfficeKind::Document,
        "spreadsheet" => OfficeKind::Spreadsheet,
        "presentation" => OfficeKind::Presentation,
        _ => return None,
    };
    Some(OfficeTemplate { id: t.id, kind, name: t.name, ext: t.ext })
}
