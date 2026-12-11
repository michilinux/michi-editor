//! The text area. The widget draws the rows near the viewport only, so memory follows the window and not
//! the file. Around it: the document, the editor state (cursor, selection, undo and redo), wrapping and
//! syntax highlighting.
// The benchmark binary (src/bin/code_view.rs) compiles these modules too and uses only part of them, and some
// helpers are used by the tests alone.
#![allow(dead_code)]

pub mod document;
pub mod editor;
pub mod highlight;
pub mod history;
pub mod widget;
pub mod width;
pub mod wrap;

pub use document::{Document, Position};
pub use editor::{Action, Editor, Motion};
pub use widget::{CodeView, Style, text_left};
