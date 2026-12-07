//! Experimental read-only text view that lays out only the lines near the viewport. See
//! `docs`-free notes in the experiment report; not wired into the editor.
#![allow(dead_code)]

pub mod document;
pub mod widget;

pub use document::Document;
pub use widget::{CodeView, stats};
