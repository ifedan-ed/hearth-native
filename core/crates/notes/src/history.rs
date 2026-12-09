//! An open page's Undo and Redo: the person's own steps, and only theirs.
//!
//! Each local edit is kept as a step: the blocks at a place before it and
//! after it (`at`, `before`, `after`), taken from what the page really
//! holds once the edit is made (a list evened out by the page is undone as
//! it was made). Typing in one line runs on as one step while it goes on;
//! a pause, another line, a change of anything but the text (a style, a
//! tick, a mark), a paste or an explicit break ([`History::cut`]) starts a
//! new one.
//!
//! Changes from elsewhere (another editor, a sync merge, the core's own
//! additions) are never undone. A remote change is carried back through
//! the steps, newest first: a step it lies wholly before moves by its
//! length, one it lies wholly after stays; where it touches a step's own
//! blocks that step, and every older one, are dropped, since undoing them
//! would put back or take away text that is no longer the person's. Redo
//! is cleared by a remote change and by any new local edit. Before a step
//! is undone its blocks are checked against the page; a mismatch (which
//! the carrying above should never leave) drops the history rather than
//! touching others' text.

use crate::blocks::{Block, Splice};
use std::time::{Duration, Instant};

/// Typing within this long of the last keystroke runs on in one step.
pub const RUN_ON: Duration = Duration::from_millis(1500);

/// The most steps kept (the oldest go first).
pub const MOST: usize = 200;

/// One change of the person's: at `at`, `before` gave way to `after`.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Where the change starts.
    pub at: usize,
    /// The blocks there before it.
    pub before: Vec<Block>,
    /// The blocks there after it.
    pub after: Vec<Block>,
}

impl Step {
    /// The change as a splice taking `after` back to `before` (what Undo
    /// does to the page).
    pub fn back(&self) -> Splice {
        Splice { at: self.at, remove: self.after.len(), insert: self.before.clone() }
    }
}

/// The open page's history.
#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// When the last step's typing was made, while it may run on.
    typing: Option<Instant>,
}

impl History {
    /// Anything to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Anything to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The next edit starts a step of its own (a paste, a caret moved).
    pub fn cut(&mut self) {
        self.typing = None;
    }

    /// Everything forgotten (the page left).
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.typing = None;
    }

    /// A local edit made at `now`: `old` (the blocks before it) gave way
    /// to `new`, `at` the index of their first. Nothing is kept when
    /// nothing changed.
    pub fn record(&mut self, at: usize, old: &[Block], new: &[Block], now: Instant) {
        let s = crate::blocks::diff(old, new);
        if s.is_empty() {
            return;
        }
        let step = Step { at: at + s.at, before: old[s.at..s.at + s.remove].to_vec(), after: s.insert };
        self.redo.clear();
        let typed = typing_only(&step);
        if typed {
            let runs_on = self.typing.is_some_and(|t| now.duration_since(t) < RUN_ON);
            if let Some(last) = self.undo.last_mut()
                && runs_on
                && last.at == step.at
                && last.after.len() == 1
                && typing_only(last)
            {
                // The same line typed on: the step keeps its start.
                last.after = step.after;
                self.typing = Some(now);
                return;
            }
        }
        self.typing = typed.then_some(now);
        self.undo.push(step);
        if self.undo.len() > MOST {
            self.undo.remove(0);
        }
    }

    /// The step Undo takes back, if `blocks` (the page now) still holds
    /// what it made; the page's change that does it is the step's
    /// [`Step::back`]. A step the page no longer matches drops the whole
    /// history (answers None).
    pub fn take_undo(&mut self, blocks: &[Block]) -> Option<Step> {
        self.typing = None;
        let s = self.undo.pop()?;
        if !holds(blocks, s.at, &s.after) {
            self.clear();
            return None;
        }
        Some(s)
    }

    /// The step Redo makes again, if the page still holds what Undo left;
    /// the change that does it is `at`: `before` replaced by `after`.
    pub fn take_redo(&mut self, blocks: &[Block]) -> Option<Step> {
        self.typing = None;
        let s = self.redo.pop()?;
        if !holds(blocks, s.at, &s.before) {
            self.clear();
            return None;
        }
        Some(s)
    }

    /// Undo was made: `step` as the page now holds it (after Undo, the
    /// blocks it put back are `before`) goes onto Redo.
    pub fn undone(&mut self, step: Step) {
        self.redo.push(step);
    }

    /// Redo was made: the step goes back onto Undo.
    pub fn redone(&mut self, step: Step) {
        self.undo.push(step);
    }

    /// A change from elsewhere, in the page's indexes now: carried back
    /// through the steps (see the module's words).
    pub fn remote(&mut self, s: &Splice) {
        self.redo.clear();
        self.typing = None;
        if s.is_empty() {
            return;
        }
        let (mut at, remove) = (s.at, s.remove);
        let grow = s.insert.len() as isize - s.remove as isize;
        for i in (0..self.undo.len()).rev() {
            let step = &mut self.undo[i];
            let end = step.at + step.after.len();
            if at + remove <= step.at {
                // Wholly before the step's blocks: they move by the
                // change's length; in older steps' indexes it is where it
                // is.
                step.at = (step.at as isize + grow) as usize;
            } else if at >= end {
                // Wholly after: in the older steps' indexes it lies where
                // it was before this step changed the length.
                at = (at as isize + step.before.len() as isize - step.after.len() as isize) as usize;
            } else {
                // It touches the step's own blocks: this step and every
                // older one would undo text that is no longer the
                // person's alone.
                self.undo.drain(..=i);
                return;
            }
        }
    }

    /// The steps to undo, oldest first (for tests).
    #[cfg(test)]
    pub(crate) fn steps(&self) -> &[Step] {
        &self.undo
    }
}

/// The page holds `want` at `at`.
fn holds(blocks: &[Block], at: usize, want: &[Block]) -> bool {
    blocks.get(at..at + want.len()).is_some_and(|b| b == want)
}

/// A step that changed one line's text and nothing else about it.
fn typing_only(s: &Step) -> bool {
    if s.before.len() != 1 || s.after.len() != 1 {
        return false;
    }
    let (a, b) = (&s.before[0], &s.after[0]);
    a.kind == b.kind
        && a.depth == b.depth
        && a.quote == b.quote
        && a.attrs == b.attrs
        && a.node.is_none()
        && b.node.is_none()
        && (a.plain().is_empty() || b.plain().is_empty() || marks_of(&a.inline) == marks_of(&b.inline))
}

/// The marks a line's text carries, in order, ignoring how much text each
/// covers (typing in a run keeps them; a mark added or taken off does
/// not).
fn marks_of(inline: &[crate::doc::Node]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in inline {
        let m = serde_json::to_string(&n.marks).unwrap_or_default();
        let k = format!("{}{}", n.kind, m);
        if out.last() != Some(&k) {
            out.push(k);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Mark, Node};

    fn line(t: &str) -> Block {
        Block::paragraph(if t.is_empty() { vec![] } else { vec![Node::text(t, vec![])] })
    }
    fn bold(t: &str) -> Block {
        Block::paragraph(vec![Node::text(t, vec![Mark { kind: "bold".into(), attrs: Default::default() }])])
    }
    fn page(ts: &[&str]) -> Vec<Block> {
        ts.iter().map(|t| line(t)).collect()
    }
    /// `page` with `step` applied as the page applies it.
    fn put(page: &mut Vec<Block>, at: usize, remove: usize, insert: Vec<Block>) {
        page.splice(at..at + remove, insert);
    }
    /// Records the edit as the session does and makes it.
    fn edit(h: &mut History, page: &mut Vec<Block>, at: usize, remove: usize, insert: Vec<Block>, now: Instant) {
        let old = page.clone();
        put(page, at, remove, insert);
        h.record(0, &old, page, now);
    }
    fn undo(h: &mut History, page: &mut Vec<Block>) -> bool {
        let Some(s) = h.take_undo(page) else { return false };
        let b = s.back();
        put(page, b.at, b.remove, b.insert);
        // Redo's step: the page now holds `before`; Redo puts `after` back.
        h.undone(s);
        true
    }
    fn redo(h: &mut History, page: &mut Vec<Block>) -> bool {
        let Some(s) = h.take_redo(page) else { return false };
        put(page, s.at, s.before.len(), s.after.clone());
        h.redone(Step { at: s.at, before: s.before, after: s.after });
        true
    }

    /// Typing in one line runs on as one step; a pause starts another.
    #[test]
    fn typing_runs_on_until_a_pause() {
        let t = Instant::now();
        let mut h = History::default();
        let mut p = page(&["", "end"]);
        edit(&mut h, &mut p, 0, 1, vec![line("H")], t);
        edit(&mut h, &mut p, 0, 1, vec![line("He")], t + Duration::from_millis(200));
        edit(&mut h, &mut p, 0, 1, vec![line("Hello")], t + Duration::from_millis(400));
        assert_eq!(h.steps().len(), 1);
        edit(&mut h, &mut p, 0, 1, vec![line("Hello there")], t + Duration::from_secs(5));
        assert_eq!(h.steps().len(), 2);
        assert!(undo(&mut h, &mut p));
        assert_eq!(p, page(&["Hello", "end"]));
        assert!(undo(&mut h, &mut p));
        assert_eq!(p, page(&["", "end"]));
        assert!(!h.can_undo());
        assert!(redo(&mut h, &mut p) && redo(&mut h, &mut p));
        assert_eq!(p, page(&["Hello there", "end"]));
        assert!(!h.can_redo());
    }

    /// A format, a tick, a paste (cut first) and a new line are steps of
    /// their own, even straight after typing.
    #[test]
    fn formatting_ticks_pastes_and_lines_are_steps_of_their_own() {
        let t = Instant::now();
        let mut h = History::default();
        let mut p = page(&[""]);
        edit(&mut h, &mut p, 0, 1, vec![line("Milk")], t);
        edit(&mut h, &mut p, 0, 1, vec![bold("Milk")], t);
        let mut task = line("Milk");
        task.kind = crate::blocks::Kind::Task;
        edit(&mut h, &mut p, 0, 1, vec![task.clone()], t);
        let mut ticked = task.clone();
        ticked.attrs.insert("checked".into(), serde_json::json!(true));
        edit(&mut h, &mut p, 0, 1, vec![ticked], t);
        h.cut();
        edit(&mut h, &mut p, 0, 1, vec![line("Milk, eggs")], t);
        edit(&mut h, &mut p, 1, 0, vec![line("Bread")], t);
        assert_eq!(h.steps().len(), 6);
        for _ in 0..6 {
            assert!(undo(&mut h, &mut p));
        }
        assert_eq!(p, page(&[""]));
    }

    /// A new edit after Undo clears Redo.
    #[test]
    fn a_new_edit_clears_redo() {
        let t = Instant::now();
        let mut h = History::default();
        let mut p = page(&["a"]);
        edit(&mut h, &mut p, 0, 1, vec![line("ab")], t);
        assert!(undo(&mut h, &mut p));
        assert!(h.can_redo());
        edit(&mut h, &mut p, 0, 1, vec![line("ac")], t + Duration::from_secs(3));
        assert!(!h.can_redo());
    }

    /// Another's change above or below the person's steps moves them; the
    /// person's Undo then takes back only their own text, the other's
    /// staying.
    #[test]
    fn undo_after_a_remote_change_elsewhere_keeps_theirs() {
        let t = Instant::now();
        let mut h = History::default();
        let mut p = page(&["one", "two", "three"]);
        edit(&mut h, &mut p, 1, 1, vec![line("two mine")], t);
        edit(&mut h, &mut p, 2, 0, vec![line("added")], t + Duration::from_secs(3));
        // Theirs: a line above everything, one at the end.
        let s = Splice { at: 0, remove: 0, insert: vec![line("theirs above")] };
        put(&mut p, 0, 0, s.insert.clone());
        h.remote(&s);
        let s = Splice { at: p.len(), remove: 0, insert: vec![line("theirs below")] };
        put(&mut p, s.at, 0, s.insert.clone());
        h.remote(&s);
        assert!(undo(&mut h, &mut p) && undo(&mut h, &mut p));
        assert_eq!(p, page(&["theirs above", "one", "two", "three", "theirs below"]));
    }

    /// A remote change in a line the person changed drops that step and
    /// every older one: Undo never puts back text over theirs.
    #[test]
    fn a_remote_change_in_my_line_is_never_undone() {
        let t = Instant::now();
        let mut h = History::default();
        let mut p = page(&["one", "two"]);
        edit(&mut h, &mut p, 0, 1, vec![line("one mine")], t);
        edit(&mut h, &mut p, 1, 1, vec![line("two mine")], t + Duration::from_secs(3));
        let s = Splice { at: 0, remove: 1, insert: vec![line("one mine and theirs")] };
        put(&mut p, 0, 1, s.insert.clone());
        h.remote(&s);
        // The newer step (line two) is still the person's alone.
        assert_eq!(h.steps().len(), 1);
        assert!(undo(&mut h, &mut p));
        assert_eq!(p, page(&["one mine and theirs", "two"]));
        assert!(!undo(&mut h, &mut p));
        assert_eq!(p, page(&["one mine and theirs", "two"]));
    }

    /// A remote change between two steps is carried back through the newer
    /// step's change of length to the older step's indexes.
    #[test]
    fn a_remote_change_is_carried_back_through_newer_steps() {
        let t = Instant::now();
        let mut h = History::default();
        let mut p = page(&["a", "b", "c"]);
        // Older step: line c changed. Newer step: two lines put after a.
        edit(&mut h, &mut p, 2, 1, vec![line("c mine")], t);
        edit(&mut h, &mut p, 1, 0, vec![line("x"), line("y")], t + Duration::from_secs(3));
        assert_eq!(p, page(&["a", "x", "y", "b", "c mine"]));
        // Theirs: b changed (index 3 now, 1 before the newer step).
        let s = Splice { at: 3, remove: 1, insert: vec![line("b theirs")] };
        put(&mut p, 3, 1, s.insert.clone());
        h.remote(&s);
        assert_eq!(h.steps().len(), 2);
        assert!(undo(&mut h, &mut p) && undo(&mut h, &mut p));
        assert_eq!(p, page(&["a", "b theirs", "c"]));
    }

    /// The page no longer holding a step (out of step: never expected)
    /// drops the history instead of touching it.
    #[test]
    fn a_step_the_page_does_not_hold_is_not_undone() {
        let t = Instant::now();
        let mut h = History::default();
        let mut p = page(&["a"]);
        edit(&mut h, &mut p, 0, 1, vec![line("ab")], t);
        p[0] = line("changed unseen");
        assert!(!undo(&mut h, &mut p));
        assert!(!h.can_undo());
        assert_eq!(p, page(&["changed unseen"]));
    }

    /// Redo is cleared by a remote change.
    #[test]
    fn a_remote_change_clears_redo() {
        let t = Instant::now();
        let mut h = History::default();
        let mut p = page(&["a", "b"]);
        edit(&mut h, &mut p, 0, 1, vec![line("ab")], t);
        assert!(undo(&mut h, &mut p));
        h.remote(&Splice { at: 1, remove: 1, insert: vec![line("theirs")] });
        assert!(!h.can_redo());
    }
}
