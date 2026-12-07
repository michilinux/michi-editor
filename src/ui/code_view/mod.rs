//! Experimental read-only text view that lays out only the lines near the viewport. See
//! `docs`-free notes in the experiment report; not wired into the editor.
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
pub use widget::{CodeView, Style, stats, text_left};
