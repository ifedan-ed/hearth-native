//! Three-way merge of a page's blocks, for the one case Yjs updates cannot
//! merge: the device edited a page offline, and meanwhile Hearth started a
//! new co-editing state (the file was changed outside, or the state was
//! dropped once written: Hearth's docs/notes-v2.md, B1 rule 3). The
//! device's edits then name items the new state never had, so they are
//! merged as lines instead: from the base both sides started from, each
//! side's changes are taken; where both changed the same lines, Hearth's
//! lines come first and the device's follow, so nothing typed is lost.

use crate::blocks::Block;

/// One change of a side against the base: base lines `start..end`
/// replaced by `lines`.
#[derive(Debug, Clone, PartialEq)]
struct Hunk {
    start: usize,
    end: usize,
    lines: Vec<Block>,
}

/// The longest common subsequence's pairs (base index, side index), by
/// dynamic programming over the part between the common ends (pages are
/// hundreds of lines; the ends shrink most merges to a few).
fn matches(base: &[Block], side: &[Block]) -> Vec<(usize, usize)> {
    let mut head = 0;
    while head < base.len() && head < side.len() && base[head] == side[head] {
        head += 1;
    }
    let mut tail = 0;
    while tail < base.len() - head
        && tail < side.len() - head
        && base[base.len() - 1 - tail] == side[side.len() - 1 - tail]
    {
        tail += 1;
    }
    let (b, s) = (&base[head..base.len() - tail], &side[head..side.len() - tail]);
    let (n, m) = (b.len(), s.len());
    // lcs[i][j]: the length for b[i..] and s[j..].
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if b[i] == s[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let mut out: Vec<(usize, usize)> = (0..head).map(|k| (k, k)).collect();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if b[i] == s[j] {
            out.push((head + i, head + j));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out.extend((0..tail).map(|k| (base.len() - tail + k, side.len() - tail + k)));
    out
}

/// A side's changes against the base, in order.
fn hunks(base: &[Block], side: &[Block]) -> Vec<Hunk> {
    let mut out = Vec::new();
    let (mut bi, mut si) = (0, 0);
    let mut pairs = matches(base, side);
    pairs.push((base.len(), side.len()));
    for (b, s) in pairs {
        if b > bi || s > si {
            out.push(Hunk { start: bi, end: b, lines: side[si..s].to_vec() });
        }
        bi = b + 1;
        si = s + 1;
    }
    out
}

/// The merge of `ours` (the device) and `theirs` (Hearth), both from
/// `base`.
pub fn merge3(base: &[Block], ours: &[Block], theirs: &[Block]) -> Vec<Block> {
    let mine = hunks(base, ours);
    let other = hunks(base, theirs);
    let mut out = Vec::new();
    let (mut a, mut b) = (0, 0);
    let mut at = 0;
    while a < mine.len() || b < other.len() {
        // The next change on either side, and every change of both sides
        // that overlaps it (touching counts: two inserts at one place).
        let start = match (mine.get(a), other.get(b)) {
            (Some(x), Some(y)) => x.start.min(y.start),
            (Some(x), None) => x.start,
            (None, Some(y)) => y.start,
            (None, None) => break,
        };
        let mut end = start;
        let (a0, b0) = (a, b);
        loop {
            let mut grew = false;
            while let Some(h) = mine.get(a).filter(|h| h.start <= end && (h.start < end || h.start == start)) {
                end = end.max(h.end);
                a += 1;
                grew = true;
            }
            while let Some(h) = other.get(b).filter(|h| h.start <= end && (h.start < end || h.start == start)) {
                end = end.max(h.end);
                b += 1;
                grew = true;
            }
            if !grew {
                break;
            }
        }
        out.extend_from_slice(&base[at..start]);
        let side = |hs: &[Hunk]| -> Vec<Block> {
            // A side's version of base[start..end]: its hunks with the
            // base lines between them.
            let mut v = Vec::new();
            let mut k = start;
            for h in hs {
                v.extend_from_slice(&base[k..h.start]);
                v.extend_from_slice(&h.lines);
                k = h.end;
            }
            v.extend_from_slice(&base[k..end]);
            v
        };
        let (m, t) = (&mine[a0..a], &other[b0..b]);
        match (m.is_empty(), t.is_empty()) {
            (true, _) => out.extend(side(t)),
            (_, true) => out.extend(side(m)),
            _ => {
                let (theirs_v, ours_v) = (side(t), side(m));
                if theirs_v == ours_v {
                    out.extend(theirs_v);
                } else {
                    // Both changed these lines: Hearth's, then the
                    // device's lines that Hearth's do not already hold.
                    let extra: Vec<Block> = ours_v.iter().filter(|l| !theirs_v.contains(l)).cloned().collect();
                    out.extend(theirs_v);
                    out.extend(extra);
                }
            }
        }
        at = end;
    }
    out.extend_from_slice(&base[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Node;

    fn l(s: &str) -> Block {
        Block::paragraph(vec![Node::text(s, vec![])])
    }
    fn ls(s: &str) -> Vec<Block> {
        s.split(' ').map(l).collect()
    }

    #[test]
    fn separate_changes_both_land() {
        let m = merge3(&ls("a b c d e"), &ls("a B c d e"), &ls("a b c D e x"));
        assert_eq!(m, ls("a B c D e x"));
    }

    #[test]
    fn the_same_change_lands_once() {
        assert_eq!(merge3(&ls("a b c"), &ls("a x c"), &ls("a x c")), ls("a x c"));
    }

    #[test]
    fn a_conflict_keeps_both_sides() {
        assert_eq!(merge3(&ls("a b c"), &ls("a mine c"), &ls("a theirs c")), ls("a theirs mine c"));
    }

    #[test]
    fn deletes_and_inserts_merge() {
        assert_eq!(merge3(&ls("a b c d"), &ls("a c d"), &ls("a b c d z")), ls("a c d z"));
        assert_eq!(merge3(&ls("a b"), &ls("x a b"), &ls("a b y")), ls("x a b y"));
    }
}
