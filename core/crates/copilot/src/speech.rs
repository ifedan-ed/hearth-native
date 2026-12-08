//! Read aloud under an answer (the web's aloud.tsx): the answer's
//! Markdown as the words to say (no code, no citation numbers, links as
//! their words), cut into pieces at sentence ends, each spoken in the
//! person's chosen voice by Hearth (`POST /copilot/speech`) and kept on
//! the device as a file the app plays, the next fetched while one plays.

use crate::markdown::{self, BlockKind};
use crate::{Copilot, Error};
use hearth_core_api::Client;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

/// The longest piece sent at once (Hearth takes 2000 characters; a
/// shorter piece starts sooner, the web's PIECE).
pub const PIECE: usize = 600;

/// An answer's Markdown as the words to say: each block's text on a line
/// of its own, code blocks and rules left out, citation numbers dropped,
/// links and emphasis as their words, a table's cells in reading order.
pub fn speakable(md: &str) -> String {
    let words = |spans: &[markdown::Span]| -> String {
        spans.iter().filter(|s| s.cite == 0).map(|s| s.text.as_str()).collect::<String>()
    };
    let mut lines: Vec<String> = Vec::new();
    for b in markdown::blocks(md, u32::MAX) {
        let line = match b.kind {
            BlockKind::Code(_) | BlockKind::Rule => continue,
            BlockKind::Table => b
                .rows
                .iter()
                .map(|r| r.iter().map(|c| words(c)).collect::<Vec<_>>().join(" "))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => words(&b.spans),
        };
        let line = squeeze(&line);
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines.join("\n")
}

/// Runs of spaces and tabs as one space, each line trimmed.
fn squeeze(s: &str) -> String {
    s.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Text cut at sentence ends (a sentence too long at a space) into pieces
/// of at most [`PIECE`] characters, as the web cuts it.
pub fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let push = |cur: &mut String, out: &mut Vec<String>| {
        let t = cur.trim();
        if !t.is_empty() {
            out.push(t.to_string());
        }
        cur.clear();
    };
    for s in sentences(text) {
        if cur.chars().count() + s.chars().count() <= PIECE {
            cur.push_str(&s);
            continue;
        }
        push(&mut cur, &mut out);
        let mut rest: Vec<char> = s.chars().collect();
        while rest.len() > PIECE {
            // The last space within the piece, if it is past its middle.
            let at = rest[..=PIECE].iter().rposition(|c| *c == ' ').filter(|a| *a > PIECE / 2).unwrap_or(PIECE);
            let head: String = rest[..at].iter().collect();
            if !head.trim().is_empty() {
                out.push(head.trim().to_string());
            }
            rest = rest[at..].to_vec();
        }
        cur = rest.into_iter().collect();
    }
    push(&mut cur, &mut out);
    out
}

/// The text's sentences, each with the stops and spaces after it.
fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut ended = false;
    for c in text.chars() {
        let stop = matches!(c, '.' | '!' | '?');
        if ended && !stop && !c.is_whitespace() {
            out.push(std::mem::take(&mut cur));
            ended = false;
        }
        cur.push(c);
        if stop || c == '\n' {
            ended = true;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl Copilot {
    /// A piece of an answer spoken in the person's voice, as an audio file
    /// on the device (MP3 or WAV, as Hearth answers), fetched once per
    /// piece's words.
    pub async fn speech(&self, api: &Client, text: &str) -> Result<PathBuf, Error> {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        let path = self.file(&format!("speech/{:016x}.audio", h.finish()))?;
        if !path.exists() {
            let part = path.with_extension("part");
            let body = serde_json::json!({ "text": text });
            let a = api.fetch_json_to(&api.copilot_speech_request(), &body, &part).await?;
            if let Some(e) = a.refusal() {
                let _ = std::fs::remove_file(&part);
                return Err(e.into());
            }
            std::fs::rename(&part, &path).map_err(|e| Error::Internal(format!("{}: {e}", path.display())))?;
        }
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_said_without_its_code_citations_or_marks() {
        let md = "## Planting\n\nTomatoes go in **after** the last frost [1].\n\n\
                  - See [the guide](/files/all/Guide.pdf)\n- Water *daily* [2, 3]\n\n\
                  ```sh\nls -l\n```\n\n| Month | Task |\n| --- | --- |\n| May | Sow |\n\n---\n\nDone.";
        assert_eq!(
            speakable(md),
            "Planting\nTomatoes go in after the last frost.\nSee the guide\nWater daily\nMonth Task\nMay Sow\nDone."
        );
    }

    #[test]
    fn pieces_end_at_sentences_and_a_long_sentence_is_cut_at_a_space() {
        let short = "One. Two? Three!";
        assert_eq!(pieces(short), vec!["One. Two? Three!"]);
        let sentence = format!("{}.", "word ".repeat(100).trim_end());
        let two = format!("{sentence} {sentence}");
        let p = pieces(&two);
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|x| x.chars().count() <= PIECE));
        let long = "word ".repeat(400);
        let p = pieces(&long);
        assert!(p.len() >= 4 && p.iter().all(|x| x.chars().count() <= PIECE && !x.ends_with(' ')));
        assert_eq!(p.join(" ").split_whitespace().count(), 400);
    }
}
