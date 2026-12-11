//! Undo and redo as inverse operations. A step records what a change removed and what it inserted,
//! and where, so undoing it is a small edit at that place: nothing here holds a copy of the document,
//! and nothing needs to rebuild or re-lay-out all of it. It knows nothing about `Document` either:
//! the editor applies the edits.

use super::document::Position;

/// Replaces `removed` with `inserted`, both starting at `at`. Undoing it is the same edit the other
/// way around. Both texts use `\n` between lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub at: Position,
    pub removed: String,
    pub inserted: String,
}

impl Edit {
    fn bytes(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}

/// Where `text` ends when it starts at `at`.
pub fn end_of(at: Position, text: &str) -> Position {
    match text.rsplit_once('\n') {
        None => Position::new(at.line, at.col + text.len()),
        Some((before, last)) => Position::new(at.line + before.matches('\n').count() + 1, last.len()),
    }
}

/// The cursor and selection, which an undo puts back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caret {
    pub cursor: Position,
    pub anchor: Option<Position>,
}

/// What kind of edit a step is, which decides whether the next one joins it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Typing,
    Backspacing,
    Deleting,
    /// Enter, a paste, deleting a word or a selection: never joined.
    Other,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub edits: Vec<Edit>,
    pub before: Caret,
    pub after: Position,
    kind: Kind,
}

impl Step {
    fn bytes(&self) -> usize {
        self.edits.iter().map(Edit::bytes).sum()
    }

    /// Whether `next` continues this step: the same kind of edit, right where this one left off.
    fn absorbs(&self, next: &Step) -> bool {
        let single = |s: &Step| s.edits.len() == 1;
        if self.kind != next.kind || !single(self) || !single(next) || next.before.anchor.is_some() {
            return false;
        }
        match self.kind {
            Kind::Typing => self.after == next.before.cursor,
            // a backspace continues backwards, from where the previous one started
            Kind::Backspacing => self.edits[0].at == next.before.cursor,
            Kind::Deleting => self.after == next.before.cursor,
            Kind::Other => false,
        }
    }

    fn absorb(&mut self, next: Step) {
        let (mine, theirs) = (&mut self.edits[0], &next.edits[0]);
        match self.kind {
            Kind::Typing => mine.inserted.push_str(&theirs.inserted),
            Kind::Backspacing => {
                mine.removed.insert_str(0, &theirs.removed);
                mine.at = theirs.at;
            }
            Kind::Deleting => mine.removed.push_str(&theirs.removed),
            Kind::Other => unreachable!("checked by absorbs"),
        }
        self.after = next.after;
    }
}

#[derive(Debug, Clone)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Whether the next step may join the last one. Anything that is not an edit clears it.
    open: bool,
    bytes: usize,
    cap: usize,
}

/// The history drops its oldest steps beyond this many bytes of removed and inserted text.
pub const DEFAULT_CAP: usize = 64 * 1024 * 1024;

impl Default for History {
    fn default() -> Self {
        History::with_cap(DEFAULT_CAP)
    }
}

impl History {
    pub fn with_cap(cap: usize) -> History {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            open: false,
            bytes: 0,
            cap,
        }
    }

    pub fn steps(&self) -> usize {
        self.undo.len()
    }

    /// How many undone steps redo can bring back.
    pub fn redo_steps(&self) -> usize {
        self.redo.len()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Something that is not an edit happened (a cursor move, a click): the next edit starts a step.
    pub fn close(&mut self) {
        self.open = false;
    }

    /// Records an edit, joining it to the last step when it continues it. A new edit discards
    /// whatever could be redone.
    pub fn record(&mut self, edits: Vec<Edit>, kind: Kind, before: Caret, after: Position) {
        self.redo.clear();
        let step = Step {
            edits,
            before,
            after,
            kind,
        };
        self.bytes += step.bytes();
        match self.undo.last_mut() {
            Some(last) if self.open && last.absorbs(&step) => last.absorb(step),
            _ => self.undo.push(step),
        }
        self.open = kind != Kind::Other;
        while self.bytes > self.cap && self.undo.len() > 1 {
            let dropped = self.undo.remove(0);
            self.bytes -= dropped.bytes();
        }
    }

    /// Moves the last step to the redo stack and returns it, to be reverted. The step is moved, not
    /// copied: undoing a paste of megabytes does not hold the text twice.
    pub fn undo(&mut self) -> Option<&Step> {
        self.open = false;
        let step = self.undo.pop()?;
        self.bytes -= step.bytes();
        self.redo.push(step);
        self.redo.last()
    }

    pub fn redo(&mut self) -> Option<&Step> {
        self.open = false;
        let step = self.redo.pop()?;
        self.bytes += step.bytes();
        self.undo.push(step);
        self.undo.last()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caret(line: usize, col: usize) -> Caret {
        Caret {
            cursor: Position::new(line, col),
            anchor: None,
        }
    }

    fn typed(col: usize, c: &str) -> (Vec<Edit>, Caret, Position) {
        (
            vec![Edit {
                at: Position::new(0, col),
                removed: String::new(),
                inserted: c.to_string(),
            }],
            caret(0, col),
            Position::new(0, col + c.len()),
        )
    }

    #[test]
    fn end_of_counts_lines_and_the_last_columns() {
        let at = Position::new(3, 4);
        assert_eq!(end_of(at, ""), at);
        assert_eq!(end_of(at, "ab"), Position::new(3, 6));
        assert_eq!(end_of(at, "ab\ncde"), Position::new(4, 3));
        assert_eq!(end_of(at, "\n\n"), Position::new(5, 0));
        assert_eq!(end_of(at, "ñ"), Position::new(3, 6), "columns are bytes");
    }

    #[test]
    fn typing_that_continues_joins_one_step() {
        let mut h = History::default();
        for (i, c) in ["a", "b", "c"].iter().enumerate() {
            let (e, b, a) = typed(i, c);
            h.record(e, Kind::Typing, b, a);
        }
        assert_eq!(h.steps(), 1);
        assert_eq!(h.undo().unwrap().edits[0].inserted, "abc");
    }

    #[test]
    fn typing_somewhere_else_or_after_a_close_starts_a_new_step() {
        let mut h = History::default();
        let (e, b, a) = typed(0, "a");
        h.record(e, Kind::Typing, b, a);
        let (e, b, a) = typed(5, "b");
        h.record(e, Kind::Typing, b, a);
        assert_eq!(h.steps(), 2);
        h.close();
        let (e, b, a) = typed(6, "c");
        h.record(e, Kind::Typing, b, a);
        assert_eq!(h.steps(), 3);
    }

    #[test]
    fn redo_steps_count_what_undo_put_back() {
        let mut h = History::default();
        let (e, b, a) = typed(0, "a");
        h.record(e, Kind::Typing, b, a);
        assert_eq!(h.redo_steps(), 0);
        h.undo();
        assert_eq!(h.redo_steps(), 1);
        h.redo();
        assert_eq!(h.redo_steps(), 0);
    }

    #[test]
    fn a_new_edit_clears_the_redo_stack() {
        let mut h = History::default();
        let (e, b, a) = typed(0, "a");
        h.record(e, Kind::Typing, b, a);
        h.undo();
        let (e, b, a) = typed(0, "b");
        h.record(e, Kind::Typing, b, a);
        assert!(h.redo().is_none());
    }

    #[test]
    fn undo_then_redo_returns_the_same_step() {
        let mut h = History::default();
        let (e, b, a) = typed(0, "a");
        h.record(e, Kind::Other, b, a);
        let undone = h.undo().unwrap().edits.clone();
        let redone = h.redo().unwrap().edits.clone();
        assert_eq!(undone, redone);
        assert_eq!(h.steps(), 1);
    }

    #[test]
    fn the_oldest_steps_go_when_the_history_outgrows_its_cap() {
        let mut h = History::with_cap(10);
        for i in 0..5 {
            let (e, b, a) = typed(i * 10, "abcd");
            h.record(e, Kind::Other, b, a);
        }
        assert_eq!(h.steps(), 2);
        assert!(h.bytes() <= 10);
        assert_eq!(
            h.undo().unwrap().edits[0].at,
            Position::new(0, 40),
            "the newest survive"
        );
    }

    #[test]
    fn a_single_step_bigger_than_the_cap_is_kept() {
        let mut h = History::with_cap(2);
        let (e, b, a) = typed(0, "abcdef");
        h.record(e, Kind::Other, b, a);
        assert_eq!(h.steps(), 1);
    }
}
