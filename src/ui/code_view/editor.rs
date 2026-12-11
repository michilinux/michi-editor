//! The document plus a cursor and a selection, and the editing actions on them. No iced in here: the
//! widget turns key presses and mouse events into `Action`s, the application applies them.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::document::{Document, Position};
use super::history::{Caret, Edit, History, Kind as StepKind, end_of};
use super::width;
use super::wrap::{VisualRows, breaks};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocStart,
    DocEnd,
    /// A signed number of lines, for PageUp and PageDown.
    Lines(isize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// With `select`, the anchor stays where it was and the cursor moves away from it.
    Move {
        motion: Motion,
        select: bool,
    },
    Insert(char),
    Paste(String),
    Enter,
    Backspace,
    Delete,
    BackspaceWord,
    DeleteWord,
    SelectAll,
    Undo,
    Redo,
    /// The input method is composing `text` at the cursor. It is not in the document yet; `cursor` is
    /// the input method's own cursor inside it, in bytes. Empty text cancels the composition.
    Preedit {
        text: String,
        cursor: Option<Range<usize>>,
    },
    /// The input method confirmed `text`: it goes into the document like typed text.
    Commit(String),
    /// The number of columns a visual row holds, or `None` when lines do not wrap. The widget says it
    /// whenever the width of the view changes; it is not an edit and ends nothing in progress.
    Wrap(Option<usize>),
    /// A mouse press: moves the cursor, or with `extend` the selection's far end.
    Click {
        at: Position,
        extend: bool,
        /// Show a position that is a row break at the end of the row before it, not the start of the
        /// one after (a click to the right of where a row ends).
        upstream: bool,
    },
    /// The mouse moving with the button held: extends the selection from where the press was.
    Drag(Position),
}

/// Text an input method is composing and has not confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preedit {
    pub text: String,
    pub cursor: Option<Range<usize>>,
}

#[derive(Debug, Clone)]
pub struct Editor {
    doc: Document,
    cursor: Position,
    anchor: Option<Position>,
    /// The column (in characters) vertical moves aim for, so a short line does not shrink it.
    want: Option<usize>,
    history: History,
    wrap: Option<usize>,
    /// Where each logical line's visual rows begin. Kept here because the editor sees every edit,
    /// the application asks where the cursor is, and the widget draws from it: one source for all.
    rows: VisualRows,
    /// The first line edited since `rows` was brought up to date.
    rows_dirty: Option<(usize, usize)>,
    preedit: Option<Preedit>,
    /// The cursor is at a row break and is shown at the end of the row before it, not at the start of
    /// the one after: the same position in the text, a different place on screen.
    upstream: bool,
    /// What `upstream` becomes when the action being performed ends; only a few actions ask for it.
    next_upstream: bool,
    /// The edits the action being performed has made so far; they become one undo step.
    pending: Vec<Edit>,
}

impl Action {
    /// Whether performing it can change the text. Undo and redo are not: they restore it.
    pub fn is_edit(&self) -> bool {
        matches!(
            self,
            Action::Insert(_)
                | Action::Commit(_)
                | Action::Paste(_)
                | Action::Enter
                | Action::Backspace
                | Action::Delete
                | Action::BackspaceWord
                | Action::DeleteWord
        )
    }
}

impl Editor {
    pub fn new(doc: Document) -> Editor {
        let mut editor = Editor {
            doc,
            cursor: Position::default(),
            anchor: None,
            want: None,
            history: History::default(),
            wrap: None,
            rows: VisualRows::new(),
            rows_dirty: Some((0, usize::MAX)),
            preedit: None,
            upstream: false,
            next_upstream: false,
            pending: Vec::new(),
        };
        editor.sync_rows();
        editor
    }

    pub fn wrap(&self) -> Option<usize> {
        self.wrap
    }

    pub fn rows(&self) -> &VisualRows {
        &self.rows
    }

    /// The visual row the cursor is in, counting from the top of the document.
    pub fn cursor_row(&self) -> usize {
        let row = self.rows.row_of(&self.doc, self.cursor);
        if self.upstream && self.breaks_of(self.cursor.line).contains(&self.cursor.col) {
            row.saturating_sub(1)
        } else {
            row
        }
    }

    fn sync_rows(&mut self) {
        let dirty = self.rows_dirty.take();
        self.rows.sync(&self.doc, self.wrap, dirty);
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn cursor(&self) -> Position {
        self.cursor
    }

    /// The selected range in document order, if any.
    pub fn selection(&self) -> Option<(Position, Position)> {
        let anchor = self.anchor?;
        (anchor != self.cursor).then(|| (anchor.min(self.cursor), anchor.max(self.cursor)))
    }

    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection()?;
        Some(self.doc.slice(a, b))
    }

    /// What is being composed, shown at the cursor but not part of the document.
    pub fn preedit(&self) -> Option<&Preedit> {
        self.preedit.as_ref()
    }

    pub fn undo_steps(&self) -> usize {
        self.history.steps()
    }

    /// Bytes of removed and inserted text the history holds: what undoing costs in memory.
    /// How many undone steps redo can bring back.
    pub fn redo_steps(&self) -> usize {
        self.history.redo_steps()
    }

    pub fn history_bytes(&self) -> usize {
        self.history.bytes()
    }

    pub fn perform(&mut self, action: Action) {
        if let Action::Wrap(cols) = action {
            self.wrap = cols;
            self.sync_rows();
            return;
        }
        let before = Caret {
            cursor: self.cursor,
            anchor: self.anchor,
        };
        let selecting = self.selection().is_some();
        let kind = match &action {
            Action::Insert(_) | Action::Commit(_) => StepKind::Typing,
            Action::Backspace if !selecting => StepKind::Backspacing,
            Action::Delete if !selecting => StepKind::Deleting,
            _ => StepKind::Other,
        };
        // composing text does not move the cursor, so it does not end where it is shown
        let keep_upstream = matches!(action, Action::Preedit { .. });
        let is_edit = action.is_edit();
        if !matches!(action, Action::Preedit { .. } | Action::Commit(_)) {
            // moving, clicking, undoing: whatever was being composed is abandoned
            self.preedit = None;
        }
        self.apply(action);
        self.upstream = if keep_upstream {
            self.upstream
        } else {
            std::mem::take(&mut self.next_upstream)
        };
        if !self.pending.is_empty() {
            let edits = std::mem::take(&mut self.pending);
            self.history.record(edits, kind, before, self.cursor);
        } else if !is_edit {
            self.history.close();
        }
        self.sync_rows();
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Undo => return self.undo(),
            Action::Redo => return self.redo(),
            _ => {}
        }
        match action {
            Action::Move { motion, select } => self.move_by(motion, select),
            Action::Insert(c) => self.replace_selection_with(c.encode_utf8(&mut [0; 4])),
            Action::Paste(text) => self.replace_selection_with(&text),
            Action::Enter => self.replace_selection_with("\n"),
            Action::Backspace => self.erase(|e| e.before(e.cursor)),
            Action::Delete => self.erase(|e| e.after(e.cursor)),
            Action::BackspaceWord => self.erase(|e| e.word_before(e.cursor)),
            Action::DeleteWord => self.erase(|e| e.word_after(e.cursor)),
            Action::Undo | Action::Redo | Action::Wrap(_) => unreachable!("handled above"),
            Action::Preedit { text, cursor } => {
                self.preedit = (!text.is_empty()).then_some(Preedit { text, cursor });
            }
            Action::Commit(text) => {
                self.preedit = None;
                if !text.is_empty() {
                    self.replace_selection_with(&text);
                }
            }
            Action::SelectAll => {
                self.anchor = Some(Position::default());
                self.cursor = self.doc.end();
                self.want = None;
            }
            Action::Click { at, extend, upstream } => {
                let at = self.doc.clamp(at);
                self.next_upstream = upstream;
                if extend {
                    self.anchor.get_or_insert(self.cursor);
                } else {
                    self.anchor = None;
                }
                self.cursor = at;
                self.want = None;
            }
            Action::Drag(at) => {
                self.anchor.get_or_insert(self.cursor);
                self.cursor = self.doc.clamp(at);
                self.want = None;
            }
        }
    }

    fn undo(&mut self) {
        let Some(step) = self.history.undo() else { return };
        for edit in step.edits.iter().rev() {
            replace(&mut self.doc, edit.at, &edit.inserted, &edit.removed);
        }
        for edit in &step.edits {
            let hi = end_of(edit.at, &edit.removed)
                .line
                .max(end_of(edit.at, &edit.inserted).line);
            touch(&mut self.rows_dirty, edit.at.line, hi);
        }
        self.cursor = step.before.cursor;
        self.anchor = step.before.anchor;
        self.want = None;
    }

    fn redo(&mut self) {
        let Some(step) = self.history.redo() else { return };
        for edit in &step.edits {
            replace(&mut self.doc, edit.at, &edit.removed, &edit.inserted);
        }
        for edit in &step.edits {
            let hi = end_of(edit.at, &edit.removed)
                .line
                .max(end_of(edit.at, &edit.inserted).line);
            touch(&mut self.rows_dirty, edit.at.line, hi);
        }
        self.cursor = step.after;
        self.anchor = None;
        self.want = None;
    }

    /// Replaces the text from `start` to `end` with `insert`, noting the edit for the undo step.
    /// Returns where the inserted text ends.
    fn splice(&mut self, start: Position, end: Position, insert: &str) -> Position {
        let start = self.doc.clamp(start);
        let removed = self.doc.slice(start, end);
        let inserted = insert.replace('\r', "");
        self.doc.delete_range(start, end);
        let at = self.doc.insert_str(start, &inserted);
        touch(&mut self.rows_dirty, start.line, end.line.max(at.line));
        if !removed.is_empty() || !inserted.is_empty() {
            self.pending.push(Edit {
                at: start,
                removed,
                inserted,
            });
        }
        at
    }

    fn move_by(&mut self, motion: Motion, select: bool) {
        if !select {
            // Left and Right with a selection only collapse it, to the edge they point at.
            if let (Some((start, end)), Motion::Left | Motion::Right) = (self.selection(), motion) {
                self.cursor = if motion == Motion::Left { start } else { end };
                self.anchor = None;
                self.want = None;
                return;
            }
            self.anchor = None;
        } else {
            self.anchor.get_or_insert(self.cursor);
        }
        let vertical = matches!(motion, Motion::Up | Motion::Down | Motion::Lines(_));
        if vertical {
            let want = self.want.unwrap_or_else(|| self.columns_before_cursor());
            (self.cursor, self.next_upstream) = self.vertical(motion, want);
            self.want = Some(want);
        } else {
            self.cursor = match motion {
                Motion::Left => self.before(self.cursor),
                Motion::Right => {
                    // arriving at a break from the left is arriving at the end of the row
                    let at = self.after(self.cursor);
                    self.next_upstream = at.line == self.cursor.line && self.breaks_of(at.line).contains(&at.col);
                    at
                }
                Motion::WordLeft => self.word_before(self.cursor),
                Motion::WordRight => self.word_after(self.cursor),
                Motion::LineStart => Position::new(self.cursor.line, self.cursor_row_parts().1.start),
                Motion::LineEnd => {
                    let (sub, row) = self.cursor_row_parts();
                    self.next_upstream = sub < self.breaks_of(self.cursor.line).len();
                    Position::new(self.cursor.line, row.end)
                }
                Motion::DocStart => Position::default(),
                Motion::DocEnd => self.doc.end(),
                Motion::Up | Motion::Down | Motion::Lines(_) => unreachable!(),
            };
            self.want = None;
        }
        if self.anchor == Some(self.cursor) {
            self.anchor = None;
        }
    }

    fn vertical(&self, motion: Motion, want: usize) -> (Position, bool) {
        let last = self.doc.line_count() - 1;
        let delta = match motion {
            Motion::Up => -1,
            Motion::Down => 1,
            Motion::Lines(n) => n,
            _ => 0,
        };
        // Past either end of the document, the cursor goes to the end of that line.
        let (mut line, mut sub) = (self.cursor.line, self.cursor_row_parts().0);
        if self.wrap.is_none() {
            let target = self.cursor.line as isize + delta;
            if target < 0 {
                return (Position::default(), false);
            }
            if target as usize > last {
                return (self.doc.end(), false);
            }
            line = target as usize;
        } else {
            // one visual row at a time: only the line it is in and its neighbour are ever looked at
            for _ in 0..delta.unsigned_abs() {
                if delta > 0 {
                    if sub < self.breaks_of(line).len() {
                        sub += 1;
                    } else if line < last {
                        (line, sub) = (line + 1, 0);
                    } else {
                        return (self.doc.end(), false);
                    }
                } else if sub > 0 {
                    sub -= 1;
                } else if line > 0 {
                    line -= 1;
                    sub = self.breaks_of(line).len();
                } else {
                    return (Position::default(), false);
                }
            }
        }
        let text = self.line(line);
        let cuts = self.breaks_of(line);
        let start = if sub == 0 { 0 } else { cuts[sub - 1] };
        let end = cuts.get(sub).copied().unwrap_or(text.len());
        let row = &text[start..end];
        let at = place(row, want);
        // reaching the end of a row that wraps on is standing at its end, not at the next row's start
        (Position::new(line, start + at), sub < cuts.len() && at == row.len())
    }

    /// Where the rows of a line after the first begin; empty if it does not wrap.
    fn breaks_of(&self, line: usize) -> Vec<usize> {
        self.wrap.map_or_else(Vec::new, |cols| breaks(self.line(line), cols))
    }

    /// The visual row `at` is in: its number inside the line and the bytes it shows. A position at a
    /// break belongs to the row that starts there.
    fn visual_row(&self, at: Position) -> (usize, Range<usize>) {
        let cuts = self.breaks_of(at.line);
        let sub = cuts.iter().filter(|&&b| b <= at.col).count();
        let start = if sub == 0 { 0 } else { cuts[sub - 1] };
        (sub, start..cuts.get(sub).copied().unwrap_or(self.line(at.line).len()))
    }

    /// The row the cursor is drawn in. Where it stands at a break it is the one that starts there,
    /// unless it was put at the end of the row before.
    fn cursor_row_parts(&self) -> (usize, Range<usize>) {
        let (sub, row) = self.visual_row(self.cursor);
        if self.upstream && sub > 0 && self.cursor.col == row.start {
            let cuts = self.breaks_of(self.cursor.line);
            let start = if sub == 1 { 0 } else { cuts[sub - 2] };
            return (sub - 1, start..row.start);
        }
        (sub, row)
    }

    fn line(&self, index: usize) -> &str {
        self.doc.line(index).unwrap_or("")
    }

    /// How many columns into its row the cursor is.
    fn columns_before_cursor(&self) -> usize {
        let start = self.cursor_row_parts().1.start;
        width::columns(&self.line(self.cursor.line)[start..self.cursor.col])
    }

    /// The position one character back (a whole grapheme cluster: a letter with its accents, an emoji
    /// sequence), or the end of the previous line.
    fn before(&self, at: Position) -> Position {
        match self.line(at.line)[..at.col].graphemes(true).next_back() {
            Some(g) => Position::new(at.line, at.col - g.len()),
            None if at.line > 0 => Position::new(at.line - 1, self.line(at.line - 1).len()),
            None => at,
        }
    }

    fn after(&self, at: Position) -> Position {
        match self.line(at.line)[at.col..].graphemes(true).next() {
            Some(g) => Position::new(at.line, at.col + g.len()),
            None if at.line + 1 < self.doc.line_count() => Position::new(at.line + 1, 0),
            None => at,
        }
    }

    /// Back over the whitespace before `at`, then over the run of one kind of character before that.
    fn word_before(&self, mut at: Position) -> Position {
        let mut seen_word = false;
        let mut kind = Kind::Space;
        loop {
            let prev = self.before(at);
            if prev == at {
                return at;
            }
            if prev.line != at.line {
                // crossing a line break: it counts as whitespace, so it ends the run
                if seen_word {
                    return at;
                }
                at = prev;
                continue;
            }
            let c = self.line(at.line)[prev.col..at.col].chars().next().unwrap();
            let k = Kind::of(c);
            if k == Kind::Space && !seen_word {
                at = prev;
                continue;
            }
            if !seen_word {
                seen_word = true;
                kind = k;
            } else if k != kind {
                return at;
            }
            at = prev;
        }
    }

    /// Forward over the whitespace after `at`, then over the run of one kind of character after that.
    fn word_after(&self, mut at: Position) -> Position {
        let mut seen_word = false;
        let mut kind = Kind::Space;
        loop {
            let next = self.after(at);
            if next == at {
                return at;
            }
            if next.line != at.line {
                if seen_word {
                    return at;
                }
                at = next;
                continue;
            }
            let c = self.line(at.line)[at.col..next.col].chars().next().unwrap();
            let k = Kind::of(c);
            if k == Kind::Space && !seen_word {
                at = next;
                continue;
            }
            if !seen_word {
                seen_word = true;
                kind = k;
            } else if k != kind {
                return at;
            }
            at = next;
        }
    }

    fn replace_selection_with(&mut self, text: &str) {
        let (start, end) = self.selection().unwrap_or((self.cursor, self.cursor));
        self.anchor = None;
        self.cursor = self.splice(start, end, text);
        self.want = None;
    }

    /// Deletes the selection, or if there is none, from the cursor to where `target` says.
    fn erase(&mut self, target: impl Fn(&Editor) -> Position) {
        let (start, end) = match self.selection() {
            Some(range) => range,
            None => {
                let other = target(self);
                (other.min(self.cursor), other.max(self.cursor))
            }
        };
        self.splice(start, end, "");
        self.cursor = self.doc.clamp(start);
        self.anchor = None;
        self.want = None;
    }
}

/// The byte of `row` a vertical move lands on when it wants to be `want` columns in: the last place
/// that is not past that column, so a wide character the column falls inside is not stepped over.
fn place(row: &str, want: usize) -> usize {
    let mut used = 0;
    for (at, cluster) in row.grapheme_indices(true) {
        let next = width::advance(used, cluster);
        if next > want {
            return at;
        }
        used = next;
    }
    row.len()
}

/// Notes in `dirty` that the lines `lo..=hi` changed.
fn touch(dirty: &mut Option<(usize, usize)>, lo: usize, hi: usize) {
    *dirty = Some(dirty.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
}

/// Replaces `old` (which starts at `at`) with `new`. All of an undo, however big the document, is
/// this on the lines it touches.
fn replace(doc: &mut Document, at: Position, old: &str, new: &str) {
    doc.delete_range(at, end_of(at, old));
    doc.insert_str(at, new);
}

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Space,
    Word,
    Other,
}

impl Kind {
    fn of(c: char) -> Kind {
        if c.is_whitespace() {
            Kind::Space
        } else if c.is_alphanumeric() || c == '_' {
            Kind::Word
        } else {
            Kind::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(text: &str) -> Editor {
        Editor::new(Document::from_text(text))
    }

    fn at(e: &mut Editor, line: usize, col: usize) {
        e.perform(Action::Click {
            at: Position::new(line, col),
            extend: false,
            upstream: false,
        });
    }

    fn mv(e: &mut Editor, motion: Motion) {
        e.perform(Action::Move { motion, select: false });
    }

    fn select(e: &mut Editor, motion: Motion) {
        e.perform(Action::Move { motion, select: true });
    }

    fn cursor(e: &Editor) -> (usize, usize) {
        (e.cursor().line, e.cursor().col)
    }

    fn text(e: &Editor) -> String {
        e.document().text()
    }

    #[test]
    fn a_new_editor_has_the_cursor_at_the_start_and_no_selection() {
        let e = editor("abc");
        assert_eq!(cursor(&e), (0, 0));
        assert_eq!(e.selection(), None);
    }

    #[test]
    fn left_and_right_move_by_character_and_cross_line_ends() {
        let mut e = editor("añ\nb");
        mv(&mut e, Motion::Right);
        mv(&mut e, Motion::Right);
        assert_eq!(cursor(&e), (0, 3), "ñ takes two bytes");
        mv(&mut e, Motion::Right);
        assert_eq!(cursor(&e), (1, 0));
        mv(&mut e, Motion::Left);
        assert_eq!(cursor(&e), (0, 3));
        mv(&mut e, Motion::Left);
        mv(&mut e, Motion::Left);
        mv(&mut e, Motion::Left);
        assert_eq!(cursor(&e), (0, 0), "stops at the start");
    }

    #[test]
    fn right_stops_at_the_end_of_the_document() {
        let mut e = editor("a");
        mv(&mut e, Motion::Right);
        mv(&mut e, Motion::Right);
        assert_eq!(cursor(&e), (0, 1));
    }

    #[test]
    fn up_and_down_keep_the_wanted_column_across_short_lines() {
        let mut e = editor("abcdef\nab\nabcdef");
        at(&mut e, 0, 5);
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (1, 2));
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (2, 5), "back to the column it came from");
        mv(&mut e, Motion::Up);
        mv(&mut e, Motion::Left);
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (2, 1), "moving sideways resets the wanted column");
    }

    #[test]
    fn up_on_the_first_line_goes_to_its_start_and_down_on_the_last_to_its_end() {
        let mut e = editor("abc\ndef");
        at(&mut e, 0, 2);
        mv(&mut e, Motion::Up);
        assert_eq!(cursor(&e), (0, 0));
        at(&mut e, 1, 1);
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (1, 3));
    }

    #[test]
    fn vertical_moves_count_characters_not_bytes() {
        let mut e = editor("ñññ\nabcdef");
        at(&mut e, 0, 4); // after two ñ
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (1, 2));
    }

    #[test]
    fn home_end_and_document_ends() {
        let mut e = editor("abc\ndef");
        at(&mut e, 0, 1);
        mv(&mut e, Motion::LineEnd);
        assert_eq!(cursor(&e), (0, 3));
        mv(&mut e, Motion::LineStart);
        assert_eq!(cursor(&e), (0, 0));
        mv(&mut e, Motion::DocEnd);
        assert_eq!(cursor(&e), (1, 3));
        mv(&mut e, Motion::DocStart);
        assert_eq!(cursor(&e), (0, 0));
    }

    #[test]
    fn page_moves_by_lines_and_stops_at_the_ends() {
        let mut e = editor("a\nb\nc\nd\ne");
        mv(&mut e, Motion::Lines(3));
        assert_eq!(cursor(&e).0, 3);
        mv(&mut e, Motion::Lines(10));
        assert_eq!(cursor(&e).0, 4);
        mv(&mut e, Motion::Lines(-10));
        assert_eq!(cursor(&e).0, 0);
    }

    #[test]
    fn word_motions_stop_at_word_ends_and_starts() {
        let mut e = editor("foo  bar_baz, qux");
        mv(&mut e, Motion::WordRight);
        assert_eq!(cursor(&e), (0, 3));
        mv(&mut e, Motion::WordRight);
        assert_eq!(cursor(&e), (0, 12), "bar_baz is one word");
        mv(&mut e, Motion::WordRight);
        assert_eq!(cursor(&e), (0, 13), "punctuation is a word of its own");
        mv(&mut e, Motion::WordLeft);
        assert_eq!(cursor(&e), (0, 12));
        mv(&mut e, Motion::WordLeft);
        assert_eq!(cursor(&e), (0, 5));
        mv(&mut e, Motion::WordLeft);
        assert_eq!(cursor(&e), (0, 0));
    }

    #[test]
    fn word_motions_cross_line_boundaries() {
        let mut e = editor("ab\ncd");
        at(&mut e, 0, 2);
        mv(&mut e, Motion::WordRight);
        assert_eq!(
            cursor(&e),
            (1, 2),
            "from the end of a line, to the end of the next word"
        );
        mv(&mut e, Motion::WordLeft);
        assert_eq!(cursor(&e), (1, 0));
        mv(&mut e, Motion::WordLeft);
        assert_eq!(cursor(&e), (0, 0));
    }

    #[test]
    fn typing_inserts_at_the_cursor_and_advances_it() {
        let mut e = editor("ac");
        at(&mut e, 0, 1);
        e.perform(Action::Insert('b'));
        e.perform(Action::Insert('ñ'));
        assert_eq!(text(&e), "abñc");
        assert_eq!(cursor(&e), (0, 4));
    }

    #[test]
    fn enter_splits_the_line() {
        let mut e = editor("abcd");
        at(&mut e, 0, 2);
        e.perform(Action::Enter);
        assert_eq!(text(&e), "ab\ncd");
        assert_eq!(cursor(&e), (1, 0));
    }

    #[test]
    fn backspace_deletes_the_character_before_and_joins_lines_at_the_start() {
        let mut e = editor("añ\nb");
        at(&mut e, 0, 3);
        e.perform(Action::Backspace);
        assert_eq!(text(&e), "a\nb");
        at(&mut e, 1, 0);
        e.perform(Action::Backspace);
        assert_eq!(text(&e), "ab");
        assert_eq!(cursor(&e), (0, 1));
        at(&mut e, 0, 0);
        e.perform(Action::Backspace);
        assert_eq!(text(&e), "ab", "nothing before the start");
    }

    #[test]
    fn delete_removes_the_character_after_and_joins_lines_at_the_end() {
        let mut e = editor("ab\ncd");
        at(&mut e, 0, 1);
        e.perform(Action::Delete);
        assert_eq!(text(&e), "a\ncd");
        e.perform(Action::Delete);
        assert_eq!(text(&e), "acd");
        mv(&mut e, Motion::DocEnd);
        e.perform(Action::Delete);
        assert_eq!(text(&e), "acd", "nothing after the end");
    }

    #[test]
    fn deleting_by_word() {
        let mut e = editor("one two three");
        at(&mut e, 0, 7);
        e.perform(Action::BackspaceWord);
        assert_eq!(text(&e), "one  three");
        assert_eq!(cursor(&e), (0, 4));
        e.perform(Action::DeleteWord);
        assert_eq!(text(&e), "one ");
    }

    #[test]
    fn shift_with_a_motion_selects() {
        let mut e = editor("hello world");
        select(&mut e, Motion::Right);
        select(&mut e, Motion::Right);
        assert_eq!(e.selection(), Some((Position::new(0, 0), Position::new(0, 2))));
        assert_eq!(e.selected_text().as_deref(), Some("he"));
        select(&mut e, Motion::WordRight);
        assert_eq!(e.selected_text().as_deref(), Some("hello"));
    }

    #[test]
    fn selecting_backwards_gives_the_same_range() {
        let mut e = editor("hello");
        at(&mut e, 0, 4);
        select(&mut e, Motion::Left);
        select(&mut e, Motion::Left);
        assert_eq!(e.selection(), Some((Position::new(0, 2), Position::new(0, 4))));
    }

    #[test]
    fn selecting_across_lines_and_then_back_to_the_anchor_leaves_no_selection() {
        let mut e = editor("ab\ncd");
        select(&mut e, Motion::Down);
        assert_eq!(e.selected_text().as_deref(), Some("ab\n"));
        select(&mut e, Motion::Up);
        assert_eq!(e.selection(), None);
    }

    #[test]
    fn a_plain_move_clears_the_selection_and_left_right_collapse_to_its_edges() {
        let mut e = editor("abcdef");
        at(&mut e, 0, 1);
        select(&mut e, Motion::Right);
        select(&mut e, Motion::Right);
        mv(&mut e, Motion::Left);
        assert_eq!(cursor(&e), (0, 1), "Left lands on the start of the selection");
        assert_eq!(e.selection(), None);
        select(&mut e, Motion::Right);
        select(&mut e, Motion::Right);
        mv(&mut e, Motion::Right);
        assert_eq!(cursor(&e), (0, 3), "Right lands on its end");
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut e = editor("hello world");
        select(&mut e, Motion::WordRight);
        e.perform(Action::Insert('X'));
        assert_eq!(text(&e), "X world");
        assert_eq!(cursor(&e), (0, 1));
        assert_eq!(e.selection(), None);
    }

    #[test]
    fn backspace_and_delete_remove_the_selection_only() {
        let mut e = editor("hello world");
        select(&mut e, Motion::WordRight);
        e.perform(Action::Backspace);
        assert_eq!(text(&e), " world");
        select(&mut e, Motion::Right);
        e.perform(Action::Delete);
        assert_eq!(text(&e), "world");
    }

    #[test]
    fn select_all_covers_the_whole_document() {
        let mut e = editor("a\nb");
        e.perform(Action::SelectAll);
        assert_eq!(e.selected_text().as_deref(), Some("a\nb"));
        e.perform(Action::Backspace);
        assert_eq!(text(&e), "");
    }

    #[test]
    fn paste_inserts_text_with_lines_and_replaces_the_selection() {
        let mut e = editor("start end");
        at(&mut e, 0, 6);
        e.perform(Action::Paste("one\ntwo ".to_string()));
        assert_eq!(text(&e), "start one\ntwo end");
        assert_eq!(cursor(&e), (1, 4));
        e.perform(Action::SelectAll);
        e.perform(Action::Paste("x".to_string()));
        assert_eq!(text(&e), "x");
    }

    #[test]
    fn click_places_the_cursor_and_clamps_it() {
        let mut e = editor("ab\ncd");
        at(&mut e, 1, 1);
        assert_eq!(cursor(&e), (1, 1));
        at(&mut e, 9, 9);
        assert_eq!(cursor(&e), (1, 2));
    }

    #[test]
    fn drag_selects_from_the_press_and_shift_click_extends() {
        let mut e = editor("abcdef");
        at(&mut e, 0, 1);
        e.perform(Action::Drag(Position::new(0, 4)));
        assert_eq!(e.selected_text().as_deref(), Some("bcd"));
        e.perform(Action::Drag(Position::new(0, 0)));
        assert_eq!(e.selected_text().as_deref(), Some("a"));
        at(&mut e, 0, 2);
        e.perform(Action::Click {
            at: Position::new(0, 5),
            extend: true,
            upstream: false,
        });
        assert_eq!(e.selected_text().as_deref(), Some("cde"));
    }

    #[test]
    fn edits_leave_the_cursor_inside_the_document() {
        let mut e = editor("abc\ndef\nghi");
        at(&mut e, 2, 3);
        e.perform(Action::Move {
            motion: Motion::DocStart,
            select: true,
        });
        e.perform(Action::Backspace);
        assert_eq!(text(&e), "");
        assert_eq!(cursor(&e), (0, 0));
    }

    fn undo(e: &mut Editor) {
        e.perform(Action::Undo);
    }

    fn redo(e: &mut Editor) {
        e.perform(Action::Redo);
    }

    fn type_str(e: &mut Editor, s: &str) {
        for c in s.chars() {
            e.perform(Action::Insert(c));
        }
    }

    #[test]
    fn undo_reverts_an_insertion_and_redo_applies_it_again() {
        let mut e = editor("ac");
        at(&mut e, 0, 1);
        e.perform(Action::Insert('b'));
        undo(&mut e);
        assert_eq!(text(&e), "ac");
        assert_eq!(cursor(&e), (0, 1), "the cursor goes back to where it was");
        redo(&mut e);
        assert_eq!(text(&e), "abc");
        assert_eq!(cursor(&e), (0, 2));
    }

    #[test]
    fn undo_and_redo_with_nothing_to_do_change_nothing() {
        let mut e = editor("abc");
        undo(&mut e);
        redo(&mut e);
        assert_eq!(text(&e), "abc");
        assert_eq!(cursor(&e), (0, 0));
    }

    #[test]
    fn consecutive_typing_is_one_undo_step() {
        let mut e = editor("");
        type_str(&mut e, "hello");
        undo(&mut e);
        assert_eq!(text(&e), "");
        redo(&mut e);
        assert_eq!(text(&e), "hello");
        assert_eq!(cursor(&e), (0, 5));
    }

    #[test]
    fn moving_the_cursor_ends_the_typing_group() {
        let mut e = editor("");
        type_str(&mut e, "ab");
        mv(&mut e, Motion::Left);
        mv(&mut e, Motion::Right);
        type_str(&mut e, "cd");
        undo(&mut e);
        assert_eq!(text(&e), "ab");
        undo(&mut e);
        assert_eq!(text(&e), "");
    }

    #[test]
    fn clicking_elsewhere_ends_the_typing_group() {
        let mut e = editor("x\ny");
        type_str(&mut e, "ab");
        at(&mut e, 1, 1);
        type_str(&mut e, "cd");
        undo(&mut e);
        assert_eq!(text(&e), "abx\ny");
        undo(&mut e);
        assert_eq!(text(&e), "x\ny");
    }

    #[test]
    fn enter_is_its_own_step() {
        let mut e = editor("");
        type_str(&mut e, "ab");
        e.perform(Action::Enter);
        type_str(&mut e, "cd");
        undo(&mut e);
        assert_eq!(text(&e), "ab\n");
        undo(&mut e);
        assert_eq!(text(&e), "ab");
        undo(&mut e);
        assert_eq!(text(&e), "");
    }

    #[test]
    fn a_run_of_backspaces_is_one_step() {
        let mut e = editor("hello");
        mv(&mut e, Motion::DocEnd);
        for _ in 0..3 {
            e.perform(Action::Backspace);
        }
        assert_eq!(text(&e), "he");
        undo(&mut e);
        assert_eq!(text(&e), "hello");
        assert_eq!(cursor(&e), (0, 5));
        redo(&mut e);
        assert_eq!(text(&e), "he");
    }

    #[test]
    fn a_run_of_deletes_is_one_step() {
        let mut e = editor("hello");
        for _ in 0..3 {
            e.perform(Action::Delete);
        }
        assert_eq!(text(&e), "lo");
        undo(&mut e);
        assert_eq!(text(&e), "hello");
        assert_eq!(cursor(&e), (0, 0));
    }

    #[test]
    fn backspacing_and_typing_are_separate_steps() {
        let mut e = editor("ab");
        mv(&mut e, Motion::DocEnd);
        e.perform(Action::Backspace);
        e.perform(Action::Insert('c'));
        undo(&mut e);
        assert_eq!(text(&e), "a");
        undo(&mut e);
        assert_eq!(text(&e), "ab");
    }

    #[test]
    fn undoing_a_backspace_at_a_line_start_restores_the_line_break() {
        let mut e = editor("ab\ncd");
        at(&mut e, 1, 0);
        e.perform(Action::Backspace);
        assert_eq!(text(&e), "abcd");
        undo(&mut e);
        assert_eq!(text(&e), "ab\ncd");
        assert_eq!(cursor(&e), (1, 0));
    }

    #[test]
    fn a_paste_with_lines_is_one_step() {
        let mut e = editor("start end");
        at(&mut e, 0, 6);
        e.perform(Action::Paste("one\ntwo\nthree ".to_string()));
        undo(&mut e);
        assert_eq!(text(&e), "start end");
        assert_eq!(cursor(&e), (0, 6));
        redo(&mut e);
        assert_eq!(text(&e), "start one\ntwo\nthree end");
        assert_eq!(cursor(&e), (2, 6));
    }

    #[test]
    fn typing_over_a_selection_is_one_step_that_restores_the_selection() {
        let mut e = editor("hello world");
        select(&mut e, Motion::WordRight);
        e.perform(Action::Insert('X'));
        assert_eq!(text(&e), "X world");
        undo(&mut e);
        assert_eq!(text(&e), "hello world");
        assert_eq!(e.selected_text().as_deref(), Some("hello"));
        redo(&mut e);
        assert_eq!(text(&e), "X world");
        assert_eq!(e.selection(), None);
    }

    #[test]
    fn deleting_a_selection_across_lines_undoes_with_its_text_and_selection() {
        let mut e = editor("one\ntwo\nthree");
        at(&mut e, 0, 2);
        e.perform(Action::Drag(Position::new(2, 2)));
        e.perform(Action::Backspace);
        assert_eq!(text(&e), "onree");
        undo(&mut e);
        assert_eq!(text(&e), "one\ntwo\nthree");
        assert_eq!(e.selected_text().as_deref(), Some("e\ntwo\nth"));
    }

    #[test]
    fn select_all_and_paste_is_one_step() {
        let mut e = editor("a\nb\nc");
        e.perform(Action::SelectAll);
        e.perform(Action::Paste("new".to_string()));
        undo(&mut e);
        assert_eq!(text(&e), "a\nb\nc");
    }

    #[test]
    fn a_new_edit_after_undo_discards_what_could_be_redone() {
        let mut e = editor("");
        type_str(&mut e, "ab");
        undo(&mut e);
        type_str(&mut e, "x");
        redo(&mut e);
        assert_eq!(text(&e), "x");
    }

    #[test]
    fn several_undos_walk_back_through_every_step_and_redos_forward() {
        let mut e = editor("");
        type_str(&mut e, "one");
        e.perform(Action::Enter);
        type_str(&mut e, "two");
        e.perform(Action::Paste(" pasted".to_string()));
        for expected in ["one\ntwo", "one\n", "one", ""] {
            undo(&mut e);
            assert_eq!(text(&e), expected);
        }
        for expected in ["one", "one\n", "one\ntwo", "one\ntwo pasted"] {
            redo(&mut e);
            assert_eq!(text(&e), expected);
        }
    }

    #[test]
    fn undo_keeps_multibyte_text_intact() {
        let mut e = editor("año");
        mv(&mut e, Motion::DocEnd);
        e.perform(Action::BackspaceWord);
        assert_eq!(text(&e), "");
        undo(&mut e);
        assert_eq!(text(&e), "año");
    }

    #[test]
    fn typing_a_long_run_stores_one_step_not_one_per_character() {
        let mut e = editor("");
        type_str(&mut e, &"x".repeat(5000));
        assert_eq!(e.undo_steps(), 1);
        assert!(e.history_bytes() < 10_000, "{}", e.history_bytes());
    }

    // "e" + combining acute: two scalars, one character on screen
    const E_ACUTE: &str = "e\u{301}";
    // man, ZWJ, woman, ZWJ, girl: five scalars, one emoji on screen
    const FAMILY: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";

    #[test]
    fn the_cursor_moves_over_a_combined_character_in_one_step() {
        let mut e = editor(&format!("a{E_ACUTE}b"));
        mv(&mut e, Motion::Right);
        mv(&mut e, Motion::Right);
        assert_eq!(cursor(&e), (0, 1 + E_ACUTE.len()));
        mv(&mut e, Motion::Left);
        assert_eq!(cursor(&e), (0, 1));
    }

    #[test]
    fn the_cursor_moves_over_an_emoji_sequence_in_one_step() {
        let mut e = editor(&format!("{FAMILY}x"));
        mv(&mut e, Motion::Right);
        assert_eq!(cursor(&e), (0, FAMILY.len()));
        mv(&mut e, Motion::Left);
        assert_eq!(cursor(&e), (0, 0));
    }

    #[test]
    fn backspace_and_delete_remove_a_whole_character() {
        let mut e = editor(&format!("a{E_ACUTE}{FAMILY}"));
        mv(&mut e, Motion::DocEnd);
        e.perform(Action::Backspace);
        assert_eq!(text(&e), format!("a{E_ACUTE}"));
        e.perform(Action::Backspace);
        assert_eq!(text(&e), "a");
        let mut e = editor(&format!("{FAMILY}{E_ACUTE}z"));
        e.perform(Action::Delete);
        assert_eq!(text(&e), format!("{E_ACUTE}z"));
        e.perform(Action::Delete);
        assert_eq!(text(&e), "z");
    }

    #[test]
    fn undoing_the_removal_of_a_combined_character_restores_all_of_it() {
        let mut e = editor(&format!("x{FAMILY}"));
        mv(&mut e, Motion::DocEnd);
        e.perform(Action::Backspace);
        undo(&mut e);
        assert_eq!(text(&e), format!("x{FAMILY}"));
    }

    #[test]
    fn vertical_moves_count_characters_as_they_look() {
        let mut e = editor(&format!("{E_ACUTE}{E_ACUTE}{E_ACUTE}\nabcdef"));
        at(&mut e, 0, 2 * E_ACUTE.len());
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (1, 2), "two characters in, not four scalars");
    }

    fn preedit(e: &mut Editor, text: &str) {
        e.perform(Action::Preedit {
            text: text.to_string(),
            cursor: None,
        });
    }

    #[test]
    fn composing_text_does_not_change_the_document_the_cursor_or_the_selection() {
        let mut e = editor("hello world");
        select(&mut e, Motion::WordRight);
        let before = (text(&e), cursor(&e), e.selection());
        preedit(&mut e, "に");
        preedit(&mut e, "にほ");
        assert_eq!((text(&e), cursor(&e), e.selection()), before);
        assert_eq!(e.preedit().map(|p| p.text.as_str()), Some("にほ"));
        assert_eq!(e.undo_steps(), 0, "nothing to undo until it is confirmed");
    }

    #[test]
    fn committing_inserts_the_text_and_ends_the_composition() {
        let mut e = editor("ab");
        at(&mut e, 0, 1);
        preedit(&mut e, "にほんご");
        e.perform(Action::Commit("日本語".to_string()));
        assert_eq!(text(&e), "a日本語b");
        assert_eq!(cursor(&e), (0, 1 + "日本語".len()));
        assert_eq!(e.preedit(), None);
    }

    #[test]
    fn an_empty_preedit_cancels_the_composition() {
        let mut e = editor("ab");
        preedit(&mut e, "に");
        preedit(&mut e, "");
        assert_eq!(e.preedit(), None);
        assert_eq!(text(&e), "ab");
    }

    #[test]
    fn moving_or_clicking_cancels_the_composition() {
        let mut e = editor("ab\ncd");
        preedit(&mut e, "に");
        mv(&mut e, Motion::Right);
        assert_eq!(e.preedit(), None);
        preedit(&mut e, "に");
        at(&mut e, 1, 0);
        assert_eq!(e.preedit(), None);
    }

    #[test]
    fn a_confirmed_composition_is_one_undo_step() {
        let mut e = editor("");
        preedit(&mut e, "こんにちは");
        e.perform(Action::Commit("こんにちは".to_string()));
        assert_eq!(e.undo_steps(), 1);
        undo(&mut e);
        assert_eq!(text(&e), "");
        assert_eq!(cursor(&e), (0, 0));
        redo(&mut e);
        assert_eq!(text(&e), "こんにちは");
    }

    #[test]
    fn committing_over_a_selection_replaces_it_in_one_step_and_undo_brings_it_back() {
        let mut e = editor("hello world");
        select(&mut e, Motion::WordRight);
        preedit(&mut e, "にほん");
        e.perform(Action::Commit("日本".to_string()));
        assert_eq!(text(&e), "日本 world");
        undo(&mut e);
        assert_eq!(text(&e), "hello world");
        assert_eq!(e.selected_text().as_deref(), Some("hello"));
    }

    #[test]
    fn each_confirmed_composition_is_its_own_undo_step() {
        // A real input method sends the next composition's preedit between two commits.
        let mut e = editor("");
        preedit(&mut e, "きょう");
        e.perform(Action::Commit("今日".to_string()));
        preedit(&mut e, "は");
        e.perform(Action::Commit("は".to_string()));
        assert_eq!(text(&e), "今日は");
        undo(&mut e);
        assert_eq!(text(&e), "今日");
        undo(&mut e);
        assert_eq!(text(&e), "");
    }

    #[test]
    fn committing_nothing_changes_nothing() {
        let mut e = editor("ab");
        e.perform(Action::Commit(String::new()));
        assert_eq!(text(&e), "ab");
        assert_eq!(e.undo_steps(), 0);
    }

    #[test]
    fn a_committed_emoji_sequence_is_one_character_to_the_cursor() {
        let mut e = editor("");
        e.perform(Action::Commit(FAMILY.to_string()));
        mv(&mut e, Motion::Left);
        assert_eq!(cursor(&e), (0, 0));
    }

    // "aaa bbb ccc ddd" at 7 columns shows as the rows "aaa bbb " and "ccc ddd"
    const SENTENCE: &str = "aaa bbb ccc ddd";

    fn wrapped(text: &str, cols: usize) -> Editor {
        let mut e = editor(text);
        e.perform(Action::Wrap(Some(cols)));
        e
    }

    #[test]
    fn down_and_up_move_between_the_rows_of_a_wrapped_line() {
        let mut e = wrapped(SENTENCE, 7);
        at(&mut e, 0, 2);
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (0, 10), "two columns into the second row");
        mv(&mut e, Motion::Up);
        assert_eq!(cursor(&e), (0, 2));
    }

    #[test]
    fn down_from_the_last_row_of_a_line_enters_the_first_row_of_the_next() {
        let mut e = wrapped("aaa bbb ccc ddd\nxyz uvw rst", 7);
        at(&mut e, 0, 10);
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (1, 2), "same column, first row of the next line");
        mv(&mut e, Motion::Up);
        assert_eq!(cursor(&e), (0, 10), "and back into the last row of the one above");
    }

    #[test]
    fn the_wanted_column_survives_a_short_row() {
        let mut e = wrapped("aaa bbb ccc ddd\nab\nxyz uvw rst", 7);
        at(&mut e, 0, 13);
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (1, 2), "the short line ends at 2");
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (2, 5), "five columns in again");
    }

    #[test]
    fn a_vertical_move_into_a_short_row_lands_at_its_end_drawn_on_that_row() {
        // rows: "aaa bbb " | "ccc " | "dddddd"; the second ends at byte 12, which is the third's start
        let mut e = wrapped("aaa bbb ccc dddddd", 7);
        at(&mut e, 0, 18);
        mv(&mut e, Motion::Up);
        assert_eq!(cursor(&e), (0, 12));
        assert_eq!(e.cursor_row(), 1, "the row it came up to, not the one it left");
    }

    #[test]
    fn up_at_the_top_and_down_at_the_bottom_go_to_the_ends_as_without_wrapping() {
        let mut e = wrapped(SENTENCE, 7);
        at(&mut e, 0, 3);
        mv(&mut e, Motion::Up);
        assert_eq!(cursor(&e), (0, 0));
        at(&mut e, 0, 10);
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (0, 15));
    }

    #[test]
    fn home_and_end_go_to_the_ends_of_the_visual_row() {
        let mut e = wrapped(SENTENCE, 7);
        at(&mut e, 0, 10);
        mv(&mut e, Motion::LineStart);
        assert_eq!(cursor(&e), (0, 8));
        mv(&mut e, Motion::LineEnd);
        assert_eq!(cursor(&e), (0, 15));
        at(&mut e, 0, 2);
        mv(&mut e, Motion::LineEnd);
        assert_eq!(
            cursor(&e),
            (0, 8),
            "after the space that hangs: the end of what the row shows"
        );
        assert_eq!(
            e.cursor_row(),
            0,
            "and it is drawn there, not at the start of the next row"
        );
        mv(&mut e, Motion::LineStart);
        assert_eq!(
            cursor(&e),
            (0, 0),
            "Home from the end of a row is the start of that row"
        );
    }

    #[test]
    fn a_page_moves_by_visual_rows() {
        let mut e = wrapped("aaa bbb ccc ddd\neee fff ggg hhh", 7);
        at(&mut e, 0, 1);
        mv(&mut e, Motion::Lines(3));
        assert_eq!(cursor(&e), (1, 9), "rows: 0.0 -> 0.1 -> 1.0 -> 1.1");
        mv(&mut e, Motion::Lines(-2));
        assert_eq!(cursor(&e), (0, 9));
    }

    #[test]
    fn shift_with_vertical_moves_selects_across_visual_rows() {
        let mut e = wrapped(SENTENCE, 7);
        at(&mut e, 0, 2);
        select(&mut e, Motion::Down);
        assert_eq!(e.selected_text().as_deref(), Some("a bbb cc"));
    }

    #[test]
    fn without_wrapping_the_motions_are_the_old_ones() {
        let mut e = editor(SENTENCE);
        at(&mut e, 0, 2);
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (0, 15));
        e.perform(Action::Wrap(Some(7)));
        e.perform(Action::Wrap(None));
        at(&mut e, 0, 10);
        mv(&mut e, Motion::LineStart);
        assert_eq!(cursor(&e), (0, 0));
    }

    #[test]
    fn telling_the_editor_the_width_does_not_end_a_run_of_typing() {
        let mut e = editor("");
        e.perform(Action::Insert('a'));
        e.perform(Action::Wrap(Some(40)));
        e.perform(Action::Insert('b'));
        assert_eq!(e.undo_steps(), 1);
        undo(&mut e);
        assert_eq!(text(&e), "");
    }

    #[test]
    fn telling_the_editor_the_width_does_not_cancel_a_composition() {
        let mut e = editor("");
        preedit(&mut e, "に");
        e.perform(Action::Wrap(Some(40)));
        assert!(e.preedit().is_some());
    }

    #[test]
    fn the_visual_rows_follow_edits_undo_and_redo() {
        let mut e = wrapped("aaa bbb ccc ddd\nx", 7);
        assert_eq!(e.rows().total(), 3, "two rows and one");
        at(&mut e, 1, 1);
        e.perform(Action::Paste("aaa bbb ccc".to_string()));
        assert_eq!(e.rows().total(), 4, "the second line now wraps too");
        undo(&mut e);
        assert_eq!(e.rows().total(), 3);
        redo(&mut e);
        assert_eq!(e.rows().total(), 4);
        e.perform(Action::Enter);
        assert_eq!(e.rows().total(), 5, "a new, empty line is a row");
    }

    #[test]
    fn the_visual_rows_follow_the_width() {
        let mut e = editor(SENTENCE);
        assert_eq!(e.rows().total(), 1);
        e.perform(Action::Wrap(Some(7)));
        assert_eq!(e.rows().total(), 2);
        e.perform(Action::Wrap(Some(30)));
        assert_eq!(e.rows().total(), 1);
        e.perform(Action::Wrap(Some(7)));
        e.perform(Action::Wrap(None));
        assert_eq!(e.rows().total(), 1);
        assert_eq!(e.wrap(), None);
    }

    #[test]
    fn the_cursor_row_counts_the_rows_above_it() {
        let mut e = wrapped("aaa bbb ccc ddd\nxyz uvw rst", 7);
        assert_eq!(e.cursor_row(), 0);
        at(&mut e, 0, 10);
        assert_eq!(e.cursor_row(), 1);
        at(&mut e, 1, 9);
        assert_eq!(e.cursor_row(), 3);
    }

    #[test]
    fn a_new_editor_has_one_row_per_line() {
        let e = editor("a\nb\nc");
        assert_eq!((e.rows().total(), e.cursor_row()), (3, 0));
    }

    #[test]
    fn vertical_moves_keep_the_visual_column_across_wide_characters() {
        let mut e = editor("日本語\nabcdef");
        at(&mut e, 0, 3); // after 日: two columns in
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (1, 2), "two columns, not one character");
        at(&mut e, 1, 4);
        mv(&mut e, Motion::Up);
        assert_eq!(cursor(&e), (0, 6), "four columns is after 日本");
    }

    #[test]
    fn a_wide_character_straddling_the_wanted_column_is_not_passed() {
        let mut e = editor("日本語\nabcdef");
        at(&mut e, 1, 3);
        mv(&mut e, Motion::Up);
        assert_eq!(
            cursor(&e),
            (0, 3),
            "column 3 is inside 本, so the cursor stays before it"
        );
    }

    #[test]
    fn the_wanted_column_survives_a_trip_through_a_wide_line() {
        let mut e = editor("abcdef\n日\nabcdef");
        at(&mut e, 0, 5);
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (1, 3), "the end of the short wide line");
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (2, 5), "five columns again");
    }

    #[test]
    fn wrapped_rows_of_wide_text_move_by_columns_too() {
        // at 8 columns: "日本語日" | "本語"
        let mut e = wrapped("日本語日本語", 8);
        at(&mut e, 0, 6); // after 日本: four columns
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (0, 18), "four columns is all of the short last row");
    }

    #[test]
    fn a_position_at_a_break_is_drawn_at_the_start_of_the_next_row_unless_asked_otherwise() {
        let mut e = wrapped(SENTENCE, 7);
        at(&mut e, 0, 8);
        assert_eq!(e.cursor_row(), 1);
        e.perform(Action::Click {
            at: Position::new(0, 8),
            extend: false,
            upstream: true,
        });
        assert_eq!(cursor(&e), (0, 8), "the same position");
        assert_eq!(e.cursor_row(), 0, "drawn at the end of the row before");
    }

    #[test]
    fn the_affinity_means_nothing_away_from_a_break() {
        let mut e = wrapped(SENTENCE, 7);
        e.perform(Action::Click {
            at: Position::new(0, 3),
            extend: false,
            upstream: true,
        });
        assert_eq!(e.cursor_row(), 0);
        e.perform(Action::Click {
            at: Position::new(0, 10),
            extend: false,
            upstream: true,
        });
        assert_eq!(e.cursor_row(), 1);
    }

    #[test]
    fn end_on_the_last_row_is_the_end_of_the_line_and_drawn_on_that_row() {
        let mut e = wrapped(SENTENCE, 7);
        at(&mut e, 0, 10);
        mv(&mut e, Motion::LineEnd);
        assert_eq!((cursor(&e), e.cursor_row()), ((0, 15), 1));
    }

    #[test]
    fn typing_after_end_adds_to_the_end_of_what_the_row_shows() {
        let mut e = wrapped("abcdefgh", 4); // rows "abcd" | "efgh": a hard cut, no space
        at(&mut e, 0, 1);
        mv(&mut e, Motion::LineEnd);
        assert_eq!((cursor(&e), e.cursor_row()), ((0, 4), 0));
        e.perform(Action::Insert('X'));
        assert_eq!(text(&e), "abcdXefgh");
        assert_eq!(cursor(&e), (0, 5));
    }

    #[test]
    fn backspace_after_end_removes_the_last_character_of_the_row() {
        let mut e = wrapped(SENTENCE, 7);
        at(&mut e, 0, 2);
        mv(&mut e, Motion::LineEnd);
        e.perform(Action::Backspace);
        assert_eq!(text(&e), "aaa bbbccc ddd", "the hanging space");
    }

    #[test]
    fn right_arrow_reaches_the_end_of_a_row_before_entering_the_next() {
        let mut e = wrapped("abcdefgh", 4);
        at(&mut e, 0, 3);
        mv(&mut e, Motion::Right);
        assert_eq!(
            (cursor(&e), e.cursor_row()),
            ((0, 4), 0),
            "after d, still on the first row"
        );
        mv(&mut e, Motion::Right);
        assert_eq!((cursor(&e), e.cursor_row()), ((0, 5), 1), "after e, on the second");
    }

    #[test]
    fn left_arrow_from_inside_the_next_row_shows_its_start_then_goes_back_a_character() {
        let mut e = wrapped("abcdefgh", 4);
        at(&mut e, 0, 5);
        mv(&mut e, Motion::Left);
        assert_eq!(
            (cursor(&e), e.cursor_row()),
            ((0, 4), 1),
            "before e: the start of the second row"
        );
        mv(&mut e, Motion::Left);
        assert_eq!((cursor(&e), e.cursor_row()), ((0, 3), 0));
    }

    #[test]
    fn every_place_on_a_wrapped_line_can_be_reached_with_the_arrows() {
        // walking right visits each byte position once, and the row never goes backwards
        let mut e = wrapped("abcdefghijkl", 4);
        let mut last_row = 0;
        let mut seen = vec![cursor(&e).1];
        for _ in 0..12 {
            mv(&mut e, Motion::Right);
            assert!(e.cursor_row() >= last_row);
            last_row = e.cursor_row();
            seen.push(cursor(&e).1);
        }
        assert_eq!(seen, (0..=12).collect::<Vec<_>>());
    }

    #[test]
    fn home_from_the_end_of_a_row_goes_to_the_start_of_that_row() {
        let mut e = wrapped("abcdefgh", 4);
        at(&mut e, 0, 6);
        mv(&mut e, Motion::LineStart);
        mv(&mut e, Motion::LineEnd);
        assert_eq!(cursor(&e), (0, 8));
        e.perform(Action::Move {
            motion: Motion::Up,
            select: false,
        });
        assert_eq!(
            (cursor(&e), e.cursor_row()),
            ((0, 4), 0),
            "up from the end of the last row: its first row end"
        );
        mv(&mut e, Motion::LineStart);
        assert_eq!(cursor(&e), (0, 0));
    }

    #[test]
    fn any_other_action_ends_the_affinity() {
        let mut e = wrapped("abcdefgh", 4);
        at(&mut e, 0, 1);
        mv(&mut e, Motion::LineEnd);
        assert_eq!(e.cursor_row(), 0);
        at(&mut e, 0, 4);
        assert_eq!(
            e.cursor_row(),
            1,
            "a plain click at the break is the start of the next row"
        );
        mv(&mut e, Motion::LineEnd);
        undo(&mut e);
        e.perform(Action::SelectAll);
        assert_ne!(e.cursor_row(), 0);
    }

    #[test]
    fn a_vertical_move_from_the_end_of_a_row_starts_from_that_row() {
        let mut e = wrapped(SENTENCE, 7);
        at(&mut e, 0, 2);
        mv(&mut e, Motion::LineEnd); // (0, 8), drawn on row 0
        mv(&mut e, Motion::Down);
        assert_eq!(e.cursor_row(), 1, "down from row 0 is row 1");
    }

    #[test]
    fn the_affinity_does_not_end_a_run_of_typing_or_the_composition_when_the_width_is_told() {
        let mut e = wrapped("abcdefgh", 4);
        at(&mut e, 0, 1);
        mv(&mut e, Motion::LineEnd);
        e.perform(Action::Wrap(Some(4)));
        assert_eq!(e.cursor_row(), 0, "telling the same width changes nothing");
    }

    #[test]
    fn only_actions_that_write_are_edits() {
        assert!(Action::Insert('a').is_edit());
        assert!(Action::Paste("x".into()).is_edit());
        assert!(Action::Backspace.is_edit());
        assert!(!Action::Undo.is_edit());
        assert!(!Action::SelectAll.is_edit());
        assert!(
            !Action::Move {
                motion: Motion::Left,
                select: false
            }
            .is_edit()
        );
    }

    #[test]
    fn vertical_moves_count_a_tab_as_the_columns_it_takes() {
        let mut e = editor("\tx\nabcdefghijkl");
        at(&mut e, 0, 1); // after the tab: eight columns in
        mv(&mut e, Motion::Down);
        assert_eq!(cursor(&e), (1, 8));
        at(&mut e, 1, 9);
        mv(&mut e, Motion::Up);
        assert_eq!(cursor(&e), (0, 2), "nine columns is after x");
        at(&mut e, 1, 8);
        mv(&mut e, Motion::Up);
        assert_eq!(cursor(&e), (0, 1), "eight columns is right after the tab, not past x");
    }
}
