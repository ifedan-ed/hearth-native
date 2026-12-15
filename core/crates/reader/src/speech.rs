//! The pieces read aloud: the web's sentences() (web/src/screens/reader
//! api.ts) on the device, so the web, the iPhone and Android cut a text
//! the same way and a piece names the same words everywhere.
//!
//! Sentences, with very short ones joined to the next (a voice reads "I."
//! oddly, and each piece is a pause) and very long ones cut at a comma or
//! a space near 600 units. Offsets are UTF-16 units, the web's.
//!
//! The web cuts sentences with the browser's Intl.Segmenter; here Unicode's
//! sentence boundaries (UAX #29, the rules Intl.Segmenter implements) do
//! it. The web's tests are this module's tests (tests.rs).

use crate::text::is_space;
use unicode_segmentation::UnicodeSegmentation;

/// A piece shorter than this (trimmed, in UTF-16 units) is joined to the
/// next one.
const SHORT: usize = 24;
/// A piece longer than this is cut...
const LONG: usize = 700;
/// ...at the last comma, semicolon or space within this many units...
const WINDOW: usize = 600;
/// ...when that is further in than this; else at the window's end.
const MIN_CUT: usize = 200;

/// A piece to read aloud and where it is in the text it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Its words.
    pub text: String,
    /// Where they start, in UTF-16 units.
    pub start: usize,
    /// Where they end.
    pub end: usize,
}

/// Cuts `text` into the pieces read aloud one at a time.
pub fn sentences(text: &str) -> Vec<Piece> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let parts = sentence_spans(text);
    let mut out = Vec::new();
    let mut pending: Option<(usize, usize)> = None;
    for p in parts {
        let span = match pending {
            Some((start, _)) => (start, p.1),
            None => p,
        };
        if trimmed_len(&units[span.0..span.1]) < SHORT {
            pending = Some(span);
            continue;
        }
        pending = None;
        let mut s = span.0;
        while span.1 - s > LONG {
            let window = &units[s..(s + WINDOW).min(units.len())];
            let cut = [last_index(window, ", "), last_index(window, "; "), last_index(window, " ")]
                .into_iter()
                .flatten()
                .max();
            let at = match cut {
                Some(c) if c > MIN_CUT => s + c + 1,
                _ => s + WINDOW,
            };
            push(&units, s, at, &mut out);
            s = at;
        }
        push(&units, s, span.1, &mut out);
    }
    if let Some((start, end)) = pending {
        push(&units, start, end, &mut out);
    }
    out
}

/// The sentences of `text` as UTF-16 spans.
fn sentence_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut at = 0; // in UTF-16 units
    for (_, s) in text.split_sentence_bound_indices() {
        let len = s.encode_utf16().count();
        spans.push((at, at + len));
        at += len;
    }
    spans
}

/// Adds `[start, end)` trimmed of white space, when it has a letter or a
/// digit.
fn push(units: &[u16], mut start: usize, mut end: usize, out: &mut Vec<Piece>) {
    while start < end && is_space(units[start]) {
        start += 1;
    }
    while end > start && is_space(units[end - 1]) {
        end -= 1;
    }
    let text = String::from_utf16_lossy(&units[start..end]);
    if text.chars().any(|c| c.is_alphabetic() || c.is_numeric()) {
        out.push(Piece { text, start, end });
    }
}

/// The length without white space at either end.
fn trimmed_len(units: &[u16]) -> usize {
    let lead = units.iter().take_while(|&&u| is_space(u)).count();
    let trail = units[lead..].iter().rev().take_while(|&&u| is_space(u)).count();
    units.len() - lead - trail
}

/// Where `needle` (ASCII) last starts in `hay`.
fn last_index(hay: &[u16], needle: &str) -> Option<usize> {
    let n: Vec<u16> = needle.encode_utf16().collect();
    if n.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - n.len()).rev().find(|&i| hay[i..i + n.len()] == *n)
}
