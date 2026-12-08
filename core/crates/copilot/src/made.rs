//! What the Copilot made as the result cards show it: a presentation, a
//! report or an infographic as Hearth builds it (its one line of state,
//! its slides or sections), saving it or a picture or page to Files, and
//! the files behind the card's Download and slides, fetched once into the
//! account's folder.
//!
//! The line of state is worked out here once for both apps, in the web's
//! words (views/Presentation.tsx, Report.tsx, Infographic.tsx: progress),
//! so a card reads the same everywhere.

use crate::{Copilot, Error, safe};
use hearth_core_api::Client;
use hearth_core_api::types::{self, InfographicView, PresentationView, ReportView};
use std::path::PathBuf;

/// What kind of thing was made: its path on Hearth's API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MadeKind {
    /// A presentation (slides).
    Presentation,
    /// A report (a Word document).
    Report,
    /// An infographic (a poster).
    Infographic,
}

impl MadeKind {
    /// The kind as a card names it (`presentation`, `report`,
    /// `infographic`).
    pub fn of(name: &str) -> Result<Self, Error> {
        Ok(match name {
            "presentation" => MadeKind::Presentation,
            "report" => MadeKind::Report,
            "infographic" => MadeKind::Infographic,
            other => return Err(Error::Internal(format!("not a made thing: {other}"))),
        })
    }

    fn name(self) -> &'static str {
        match self {
            MadeKind::Presentation => "presentation",
            MadeKind::Report => "report",
            MadeKind::Infographic => "infographic",
        }
    }
}

/// One slide or section of a made thing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MadePart {
    /// Its title (a slide's, a section's heading).
    pub title: String,
    /// Written.
    pub ready: bool,
    /// A slide's version (its picture's name changes with it; empty for a
    /// section).
    pub version: String,
    /// A section's first words, or what it holds ("1 table · 2 figures").
    pub detail: String,
}

/// A presentation's theme the person may switch to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Theme {
    /// Hearth's id of it.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// A presentation, report or infographic as the card shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Made {
    /// Its title.
    pub title: String,
    /// `building`, `done` or `failed`.
    pub status: String,
    /// The card's one line of state ("3 of 8 written", "8 slides").
    pub line: String,
    /// The file it was saved as (0: not saved).
    pub saved: i64,
    /// The person's own (a chat shared by link shows another's; nothing
    /// can be saved from it).
    pub mine: bool,
    /// The slides (with the sources slide last) or the sections.
    pub parts: Vec<MadePart>,
    /// A presentation's theme now.
    pub theme: String,
    /// The themes it may switch to.
    pub themes: Vec<Theme>,
    /// An infographic's size, for its picture's shape.
    pub width: f64,
    /// An infographic's size.
    pub height: f64,
}

/// `n` of something, said as the web says it ("1 slide", "3 slides").
fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 { one.to_string() } else { many.replace('#', &n.to_string()) }
}

fn joined(parts: Vec<String>) -> String {
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// A presentation as the card shows it (Presentation.tsx's progress).
pub fn presentation(v: &PresentationView) -> Made {
    let note = v.note.clone().unwrap_or_default();
    let flag = |f: fn(&types::SlideState) -> bool| v.slides.iter().filter(|s| f(s)).count();
    let making = v.slides.iter().filter(|s| s.picture.as_deref() == Some("pending")).count();
    let lost = v.slides.iter().filter(|s| s.picture.as_deref() == Some("failed")).count();
    let line = match v.status.as_str() {
        "failed" => v.error.clone().filter(|e| !e.is_empty()).unwrap_or_else(|| "Could not be made".into()),
        "done" => {
            let cut = flag(|s| s.trimmed == Some(true));
            let plain = flag(|s| s.failed == Some(true));
            joined(vec![
                format!("{} slides", v.slides.len()),
                note,
                if cut > 0 { format!("{cut} shortened to fit") } else { String::new() },
                if plain > 0 { format!("{plain} not written") } else { String::new() },
                if lost > 0 {
                    count(lost, "1 picture could not be made", "# pictures could not be made")
                } else {
                    String::new()
                },
            ])
        }
        _ if v.outline.is_empty() => "Planning".into(),
        _ => {
            let written = flag(|s| s.ready && s.sources != Some(true));
            let line = format!("{written} of {} written", v.outline.len());
            if making > 0 {
                format!("{line} · {}", count(making, "1 picture being made", "# pictures being made"))
            } else {
                line
            }
        }
    };
    let slide = |title: &str, s: Option<&types::SlideState>| MadePart {
        title: title.to_string(),
        ready: s.is_some_and(|s| s.ready),
        version: s.and_then(|s| s.version.clone()).unwrap_or_default(),
        detail: String::new(),
    };
    let mut parts: Vec<MadePart> =
        v.outline.iter().enumerate().map(|(i, l)| slide(&l.title, v.slides.get(i))).collect();
    if v.slides.len() > v.outline.len() {
        parts.push(slide("Sources", v.slides.last()));
    }
    Made {
        title: v.title.clone(),
        status: v.status.clone(),
        line,
        saved: v.saved.unwrap_or(0),
        mine: v.mine,
        parts,
        theme: v.theme.clone(),
        themes: v.themes.iter().map(|t| Theme { id: t.id.clone(), name: t.name.clone() }).collect(),
        width: 0.0,
        height: 0.0,
    }
}

/// A report as the card shows it (Report.tsx's progress and parts).
pub fn report(v: &ReportView) -> Made {
    let total = v.sections.len();
    let line = match v.status.as_str() {
        "failed" => v.error.clone().filter(|e| !e.is_empty()).unwrap_or_else(|| "Could not be made".into()),
        "done" => {
            let plain = v.sections.iter().filter(|s| s.failed == Some(true)).count();
            let lost = v.sections.iter().filter(|s| s.picture.as_deref() == Some("failed")).count();
            joined(vec![
                count(total, "1 section", "# sections"),
                v.note.clone().unwrap_or_default(),
                if plain > 0 { format!("{plain} not written in full") } else { String::new() },
                if lost > 0 {
                    count(lost, "1 picture could not be made", "# pictures could not be made")
                } else {
                    String::new()
                },
            ])
        }
        _ if total == 0 => "Planning".into(),
        _ => format!("{} of {total} written", v.sections.iter().filter(|s| s.ready).count()),
    };
    let parts = v
        .sections
        .iter()
        .map(|s| {
            let holds = joined(vec![
                s.tables.filter(|n| *n > 0).map(|n| count(n as usize, "1 table", "# tables")).unwrap_or_default(),
                s.figures.filter(|n| *n > 0).map(|n| count(n as usize, "1 figure", "# figures")).unwrap_or_default(),
            ]);
            MadePart {
                title: s.heading.clone(),
                ready: s.ready,
                version: String::new(),
                detail: if s.ready {
                    joined(vec![s.lead.clone().unwrap_or_default(), holds])
                } else {
                    "Being written".into()
                },
            }
        })
        .collect();
    Made {
        title: v.title.clone(),
        status: v.status.clone(),
        line,
        saved: v.saved.unwrap_or(0),
        mine: v.mine,
        parts,
        ..Default::default()
    }
}

/// An infographic as the card shows it (Infographic.tsx's progress).
pub fn infographic(v: &InfographicView) -> Made {
    let n = v.sections.len();
    let line = match v.status.as_str() {
        "failed" => v.error.clone().filter(|e| !e.is_empty()).unwrap_or_else(|| "Could not be made".into()),
        "done" => joined(vec![
            count(n, "1 section", "# sections"),
            v.trimmed.filter(|t| *t > 0).map(|t| format!("{t} left out to fit")).unwrap_or_default(),
        ]),
        _ if n == 0 => "Planning".into(),
        _ if (v.written as usize) < n => format!("{} of {n} written", v.written),
        _ => "Laying out".into(),
    };
    Made {
        title: v.title.clone(),
        status: v.status.clone(),
        line,
        saved: v.saved.unwrap_or(0),
        mine: v.mine,
        width: v.width,
        height: v.height,
        ..Default::default()
    }
}

/// A file saved to Files: its id and where it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Saved {
    /// Hearth's id of the file.
    pub id: i64,
    /// Its path in Files.
    pub path: String,
}

impl Copilot {
    /// A presentation's, report's or infographic's state on Hearth.
    pub async fn made(&self, api: &Client, kind: MadeKind, key: &str) -> Result<Made, Error> {
        Ok(match kind {
            MadeKind::Presentation => presentation(&api.copilot_presentation(key).await?),
            MadeKind::Report => report(&api.copilot_report(key).await?),
            MadeKind::Infographic => infographic(&api.copilot_infographic(key).await?),
        })
    }

    /// Saves a presentation, report or infographic to Files (Hearth's top
    /// folder, named by its title).
    pub async fn save_made(&self, api: &Client, kind: MadeKind, key: &str) -> Result<Saved, Error> {
        let body = types::CopilotPresentationSaveInputBody::default();
        let s = match kind {
            MadeKind::Presentation => api.copilot_presentation_save(key, &body).await?,
            MadeKind::Report => api.copilot_report_save(key, &body).await?,
            MadeKind::Infographic => api.copilot_infographic_save(key, &body).await?,
        };
        Ok(Saved { id: s.id, path: s.path })
    }

    /// Switches a presentation to another theme; its slides are drawn
    /// anew (and it is no longer the file saved before).
    pub async fn retheme(&self, api: &Client, key: &str, theme: &str) -> Result<Made, Error> {
        let body = types::CopilotPresentationThemeInputBody { theme: theme.to_string() };
        Ok(presentation(&api.copilot_presentation_theme(key, &body).await?))
    }

    /// Saves a picture the Copilot made to Files (when the Copilot may not
    /// use Files, what it makes stays in the chat until saved).
    pub async fn save_picture(&self, api: &Client, key: &str) -> Result<Saved, Error> {
        let s = api.copilot_picture_save(key).await?;
        Ok(Saved { id: s.id, path: s.path })
    }

    /// Saves a page the Copilot made to Files.
    pub async fn save_page(&self, api: &Client, key: &str) -> Result<Saved, Error> {
        let s = api.copilot_page_save(key).await?;
        Ok(Saved { id: s.id, path: s.path })
    }

    /// A presentation's slide `n` (from 1) as a picture (SVG) on the
    /// device; a slide's version names its picture for good, so each is
    /// fetched once.
    pub async fn slide(&self, api: &Client, key: &str, n: u32, version: &str) -> Result<PathBuf, Error> {
        let path = self.file(&format!("slides/{}-{n}-{}.svg", safe(key), safe(version)))?;
        if !path.exists() {
            self.fetch(api, &api.copilot_presentation_slide_request(key, n as i64), &path).await?;
        }
        Ok(path)
    }

    /// An infographic's poster (SVG) on the device, for the card.
    pub async fn poster(&self, api: &Client, key: &str) -> Result<PathBuf, Error> {
        let path = self.file(&format!("posters/{}.svg", safe(key)))?;
        if !path.exists() {
            self.fetch(api, &api.copilot_infographic_picture_request(key), &path).await?;
        }
        Ok(path)
    }

    /// The file behind a made thing's Download (the presentation's .pptx,
    /// the report's .docx, the infographic's picture), fetched anew each
    /// time (it changes with a theme or a revision), named after `title`,
    /// for the system's share sheet.
    pub async fn made_file(&self, api: &Client, kind: MadeKind, key: &str, title: &str) -> Result<PathBuf, Error> {
        let (req, ext) = match kind {
            MadeKind::Presentation => (api.copilot_presentation_file_request(key), Some("pptx")),
            MadeKind::Report => (api.copilot_report_file_request(key), Some("docx")),
            MadeKind::Infographic => (api.copilot_infographic_file_request(key), None),
        };
        self.download(api, &req, kind.name(), title, ext).await
    }

    /// A picture's file as downloaded (the full picture, named after it),
    /// for the share sheet.
    pub async fn picture_file(&self, api: &Client, key: &str, title: &str) -> Result<PathBuf, Error> {
        self.download(api, &api.copilot_picture_request(key, None, Some(true)), "picture", title, None).await
    }

    /// Fetches a download into `downloads/<what>/`, named `title.<ext>`; a
    /// picture's extension (`ext` none) is read from its first bytes, as
    /// Hearth sends PNG, JPEG, WebP or SVG.
    async fn download(
        &self,
        api: &Client,
        req: &hearth_core_api::RawRequest,
        what: &str,
        title: &str,
        ext: Option<&str>,
    ) -> Result<PathBuf, Error> {
        let part = self.file(&format!("downloads/{what}/.part"))?;
        self.fetch(api, req, &part).await?;
        let ext = match ext {
            Some(e) => e,
            None => picture_ext(&std::fs::read(&part).map_err(|e| Error::Internal(format!("download: {e}")))?),
        };
        let path = part.with_file_name(format!("{}.{ext}", file_name(title)));
        std::fs::rename(&part, &path).map_err(|e| Error::Internal(format!("{}: {e}", path.display())))?;
        Ok(path)
    }
}

/// A picture's extension from its first bytes (SVG when it is none of
/// the others: Hearth's figures and posters are text).
pub fn picture_ext(head: &[u8]) -> &'static str {
    if head.starts_with(b"\x89PNG") {
        "png"
    } else if head.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpg"
    } else if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        "webp"
    } else {
        "svg"
    }
}

/// A name as a file's name on the device: no folder separators, no
/// control characters, never empty.
pub fn file_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if c == '/' || c == '\\' || c.is_control() { '-' } else { c }).collect();
    let n = n.trim().trim_start_matches('.').to_string();
    if n.is_empty() { "Copilot".into() } else { n }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(status: &str, outline: usize, slides: Vec<types::SlideState>) -> PresentationView {
        PresentationView {
            status: status.into(),
            title: "Harbour".into(),
            outline: (0..outline)
                .map(|i| types::OutlineLine { kind: "bullets".into(), title: format!("Slide {i}") })
                .collect(),
            slides,
            mine: true,
            ..Default::default()
        }
    }

    fn slide(ready: bool) -> types::SlideState {
        types::SlideState { ready, version: Some("v1".into()), ..Default::default() }
    }

    #[test]
    fn a_presentation_says_how_far_it_is_as_the_web_does() {
        assert_eq!(presentation(&deck("building", 0, vec![])).line, "Planning");
        let mut pending = slide(false);
        pending.picture = Some("pending".into());
        let m = presentation(&deck("building", 3, vec![slide(true), pending]));
        assert_eq!(m.line, "1 of 3 written · 1 picture being made");
        assert_eq!(m.parts.len(), 3);
        assert!(m.parts[0].ready && !m.parts[2].ready);
        // Done, one shortened, with a sources slide after the outline.
        let mut cut = slide(true);
        cut.trimmed = Some(true);
        let mut sources = slide(true);
        sources.sources = Some(true);
        let m = presentation(&deck("done", 2, vec![slide(true), cut, sources]));
        assert_eq!(m.line, "3 slides · 1 shortened to fit");
        assert_eq!(m.parts.last().unwrap().title, "Sources");
        let mut failed = deck("failed", 0, vec![]);
        failed.error = Some("Out of time".into());
        assert_eq!(presentation(&failed).line, "Out of time");
    }

    #[test]
    fn a_report_and_an_infographic_say_how_far_they_are() {
        let section = |ready: bool, tables: i64| types::ReportSection {
            heading: "Costs".into(),
            ready,
            tables: Some(tables),
            lead: Some("What it costs.".into()),
            ..Default::default()
        };
        let r = ReportView {
            status: "building".into(),
            sections: vec![section(true, 2), section(false, 0)],
            ..Default::default()
        };
        let m = report(&r);
        assert_eq!(m.line, "1 of 2 written");
        assert_eq!(m.parts[0].detail, "What it costs. · 2 tables");
        assert_eq!(m.parts[1].detail, "Being written");
        let i = InfographicView {
            status: "building".into(),
            sections: vec!["a".into(), "b".into()],
            written: 2,
            ..Default::default()
        };
        assert_eq!(infographic(&i).line, "Laying out");
        let i = InfographicView { status: "done".into(), sections: vec!["a".into()], trimmed: Some(2), ..i };
        assert_eq!(infographic(&i).line, "1 section · 2 left out to fit");
    }

    #[test]
    fn a_download_is_named_safely_and_a_picture_by_its_bytes() {
        assert_eq!(file_name("../Plans/2026"), "-Plans-2026");
        assert_eq!(file_name("  "), "Copilot");
        assert_eq!(picture_ext(b"\x89PNG\r\n"), "png");
        assert_eq!(picture_ext(&[0xff, 0xd8, 0xff, 0xe0]), "jpg");
        assert_eq!(picture_ext(b"RIFF\0\0\0\0WEBPVP8 "), "webp");
        assert_eq!(picture_ext(b"<svg xmlns"), "svg");
    }
}
