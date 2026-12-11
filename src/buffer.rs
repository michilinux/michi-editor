use std::path::PathBuf;

use encoding_rs::{Encoding, UTF_8};

use crate::encoding::{self, Eol};
use crate::i18n::{self, Key, Lang};
use crate::syntax::Syntax;
use crate::ui::code_view::{Document, Editor};

pub struct Buffer {
    pub path: Option<PathBuf>,
    pub content: Editor,
    pub encoding: &'static Encoding,
    pub bom: bool,
    pub eol: Eol,
    pub dirty: bool,
    /// Binary files are shown lossily and can never be written back.
    pub read_only: bool,
    pub syntax: Syntax,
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
            content: Editor::new(Document::new()),
            encoding: UTF_8,
            bom: false,
            eol: Eol::Lf,
            dirty: false,
            read_only: false,
            syntax: Syntax::Plain,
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
            content: Editor::new(Document::from_text(&d.text)),
            encoding: d.encoding,
            bom: d.bom,
            eol: d.eol,
            dirty: false,
            read_only: d.binary,
            syntax,
        }
    }

    /// The whole text, lines joined by `\n`.
    pub fn text(&self) -> String {
        self.content.document().text()
    }

    /// The name a tab shows.
    pub fn title(&self, lang: Lang) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map_or_else(
            || i18n::text(lang, Key::Untitled).to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, SaveError> {
        if self.read_only {
            return Err(SaveError::ReadOnly);
        }
        encoding::encode(&self.text(), self.encoding, self.bom, self.eol).map_err(|u| SaveError::Unmappable(u.chars))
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
        assert!(as_latin1.text().contains("cafÃ©"));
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
