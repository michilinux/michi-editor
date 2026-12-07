//! The document plus a cursor and a selection, and the editing actions on them. No iced in here: the
//! widget turns key presses and mouse events into `Action`s, the application applies them.

use super::document::{Document, Position};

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
    /// A mouse press: moves the cursor, or with `extend` the selection's far end.
    Click {
        at: Position,
        extend: bool,
    },
    /// The mouse moving with the button held: extends the selection from where the press was.
    Drag(Position),
}

#[derive(Debug, Clone)]
pub struct Editor {
    doc: Document,
    cursor: Position,
    anchor: Option<Position>,
    /// The column (in characters) vertical moves aim for, so a short line does not shrink it.
    want: Option<usize>,
}

impl Editor {
    pub fn new(doc: Document) -> Editor {
        Editor {
            doc,
            cursor: Position::default(),
            anchor: None,
            want: None,
        }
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

    pub fn perform(&mut self, action: Action) {
        match action {
            Action::Move { motion, select } => self.move_by(motion, select),
            Action::Insert(c) => self.replace_selection_with(c.encode_utf8(&mut [0; 4])),
            Action::Paste(text) => self.replace_selection_with(&text),
            Action::Enter => self.replace_selection_with("\n"),
            Action::Backspace => self.erase(|e| e.before(e.cursor)),
            Action::Delete => self.erase(|e| e.after(e.cursor)),
            Action::BackspaceWord => self.erase(|e| e.word_before(e.cursor)),
            Action::DeleteWord => self.erase(|e| e.word_after(e.cursor)),
            Action::SelectAll => {
                self.anchor = Some(Position::default());
                self.cursor = self.doc.end();
                self.want = None;
            }
            Action::Click { at, extend } => {
                let at = self.doc.clamp(at);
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
            let want = self.want.unwrap_or_else(|| self.chars_before(self.cursor));
            self.cursor = self.vertical(motion, want);
            self.want = Some(want);
        } else {
            self.cursor = match motion {
                Motion::Left => self.before(self.cursor),
                Motion::Right => self.after(self.cursor),
                Motion::WordLeft => self.word_before(self.cursor),
                Motion::WordRight => self.word_after(self.cursor),
                Motion::LineStart => Position::new(self.cursor.line, 0),
                Motion::LineEnd => Position::new(self.cursor.line, self.line(self.cursor.line).len()),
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

    fn vertical(&self, motion: Motion, want: usize) -> Position {
        let last = self.doc.line_count() - 1;
        let delta = match motion {
            Motion::Up => -1,
            Motion::Down => 1,
            Motion::Lines(n) => n,
            _ => 0,
        };
        let target = self.cursor.line as isize + delta;
        // Past either end of the document, the cursor goes to the end of that line.
        if target < 0 {
            return Position::default();
        }
        if target as usize > last {
            return self.doc.end();
        }
        let line = target as usize;
        let text = self.line(line);
        let col = text.char_indices().nth(want).map_or(text.len(), |(i, _)| i);
        Position::new(line, col)
    }

    fn line(&self, index: usize) -> &str {
        self.doc.line(index).unwrap_or("")
    }

    fn chars_before(&self, at: Position) -> usize {
        self.line(at.line)[..at.col].chars().count()
    }

    /// The position one character back, or the end of the previous line.
    fn before(&self, at: Position) -> Position {
        match self.line(at.line)[..at.col].chars().next_back() {
            Some(c) => Position::new(at.line, at.col - c.len_utf8()),
            None if at.line > 0 => Position::new(at.line - 1, self.line(at.line - 1).len()),
            None => at,
        }
    }

    fn after(&self, at: Position) -> Position {
        match self.line(at.line)[at.col..].chars().next() {
            Some(c) => Position::new(at.line, at.col + c.len_utf8()),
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
        if let Some((start, end)) = self.selection() {
            self.doc.delete_range(start, end);
            self.cursor = start;
        }
        self.anchor = None;
        self.cursor = self.doc.insert_str(self.cursor, text);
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
        self.doc.delete_range(start, end);
        self.cursor = start;
        self.anchor = None;
        self.want = None;
    }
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
}
