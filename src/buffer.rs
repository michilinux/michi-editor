use std::path::PathBuf;

use encoding_rs::{Encoding, UTF_8};
use iced::widget::text_editor;

use crate::encoding::{self, Eol};
use crate::history::History;
use crate::syntax::Syntax;

/// How many steps of undo a buffer keeps.
const UNDO_STEPS: usize = 200;

pub struct Snapshot {
    text: String,
    cursor: text_editor::Cursor,
}

/// Edits of one kind in a row are one undo step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    Backspace,
    Delete,
}

pub struct Buffer {
    pub path: Option<PathBuf>,
    pub content: text_editor::Content,
    pub encoding: &'static Encoding,
    pub bom: bool,
    pub eol: Eol,
    pub dirty: bool,
    /// Binary files are shown lossily and can never be written back.
    pub read_only: bool,
    pub syntax: Syntax,
    history: History<Snapshot>,
    last_edit: Option<EditKind>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    ReadOnly,
    Unmappable(Vec<char>),
}

impl Buffer {
    pub fn empty() -> Buffer {
        Buffer {
            path: None,
            content: text_editor::Content::new(),
            encoding: UTF_8,
            bom: false,
            eol: Eol::Lf,
            dirty: false,
            read_only: false,
            syntax: Syntax::Plain,
            history: History::new(UNDO_STEPS),
            last_edit: None,
        }
    }

    pub fn from_bytes(path: PathBuf, bytes: &[u8]) -> Buffer {
        Buffer::from_decoded(path, encoding::decode(bytes))
    }

    /// The same file read again as `enc`, for when the detected encoding was wrong.
    pub fn from_bytes_as(path: PathBuf, bytes: &[u8], enc: &'static Encoding) -> Buffer {
        Buffer::from_decoded(path, encoding::decode_as(bytes, enc))
    }

    fn from_decoded(path: PathBuf, d: encoding::Decoded) -> Buffer {
        let syntax = Syntax::from_path(&path);
        Buffer {
            path: Some(path),
            content: text_editor::Content::with_text(&d.text),
            encoding: d.encoding,
            bom: d.bom,
            eol: d.eol,
            dirty: false,
            read_only: d.binary,
            syntax,
            history: History::new(UNDO_STEPS),
            last_edit: None,
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.content.text(),
            cursor: self.content.cursor(),
        }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.content = text_editor::Content::with_text(&snapshot.text);
        self.content.move_to(snapshot.cursor);
        self.dirty = true;
        self.last_edit = None;
    }

    /// Remembers the text as it is now, as one step to go back to.
    pub fn checkpoint(&mut self) {
        let snapshot = self.snapshot();
        self.history.record(snapshot);
        self.last_edit = None;
    }

    /// Call before applying an edit: starts a new undo step unless the previous edit was of the same
    /// `kind` with nothing in between. `None` always starts a new step.
    pub fn before_edit(&mut self, kind: Option<EditKind>) {
        if kind.is_none() || kind != self.last_edit {
            self.checkpoint();
        }
        self.last_edit = kind;
    }

    /// The cursor moved, so the next edit starts a new undo step.
    pub fn moved(&mut self) {
        self.last_edit = None;
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.history.undo(self.snapshot()) {
            self.restore(previous);
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.history.redo(self.snapshot()) {
            self.restore(next);
        }
    }

    /// The name a tab shows.
    pub fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| "sin título".to_string(), |n| n.to_string_lossy().into_owned())
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, SaveError> {
        if self.read_only {
            return Err(SaveError::ReadOnly);
        }
        encoding::encode(&self.content.text(), self.encoding, self.bom, self.eol)
            .map_err(|u| SaveError::Unmappable(u.chars))
    }
}

/// Removes tab `i`. Closing the last tab leaves one empty buffer, and `active` keeps pointing at
/// the same buffer unless that buffer is the one closed.
pub fn close_tab(tabs: &mut Vec<Buffer>, active: &mut usize, i: usize) {
    tabs.remove(i);
    if tabs.is_empty() {
        tabs.push(Buffer::empty());
    }
    if i < *active {
        *active -= 1;
    }
    *active = (*active).min(tabs.len() - 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Buffer {
        Buffer::from_bytes(PathBuf::from(name), b"")
    }

    #[test]
    fn to_bytes_on_read_only_errors() {
        let b = Buffer::from_bytes("x.bin".into(), b"ab\0cd");
        assert!(b.read_only);
        assert_eq!(b.to_bytes(), Err(SaveError::ReadOnly));
    }

    #[test]
    fn from_bytes_preserves_encoding_on_to_bytes() {
        let bytes = b"caf\xe9 au lait, cr\xe8me br\xfbl\xe9e et \xe0 la carte\r\n";
        let b = Buffer::from_bytes("x.txt".into(), bytes);
        assert_eq!(b.to_bytes().unwrap(), bytes);
    }

    #[test]
    fn reading_again_as_another_encoding_changes_the_text() {
        let bytes = "café\n".as_bytes();
        let as_latin1 = Buffer::from_bytes_as("x.txt".into(), bytes, encoding_rs::WINDOWS_1252);
        assert!(as_latin1.content.text().contains("cafÃ©"));
        assert_eq!(as_latin1.encoding, encoding_rs::WINDOWS_1252);
    }

    #[test]
    fn trailing_newline_survives_a_roundtrip() {
        let b = Buffer::from_bytes("x.txt".into(), b"a\nb\n");
        assert_eq!(b.to_bytes().unwrap(), b"a\nb\n");
    }

    #[test]
    fn close_last_tab_leaves_empty_buffer() {
        let mut tabs = vec![named("a")];
        let mut active = 0;
        close_tab(&mut tabs, &mut active, 0);
        assert_eq!(tabs.len(), 1);
        assert!(tabs[0].path.is_none());
        assert_eq!(active, 0);
    }

    #[test]
    fn close_before_active_keeps_active_buffer() {
        let mut tabs = vec![named("a"), named("b"), named("c")];
        let mut active = 2;
        close_tab(&mut tabs, &mut active, 0);
        assert_eq!(tabs[active].path.as_deref(), Some("c".as_ref()));
    }

    #[test]
    fn close_active_last_tab_selects_the_previous() {
        let mut tabs = vec![named("a"), named("b")];
        let mut active = 1;
        close_tab(&mut tabs, &mut active, 1);
        assert_eq!(tabs[active].path.as_deref(), Some("a".as_ref()));
    }
}
