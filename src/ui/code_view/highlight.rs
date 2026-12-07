//! Syntax colours for the rows near the viewport, without a pass over the document.
//!
//! The tokenizer carries a state from line to line (an open `"""` string, a Markdown fence). To
//! colour line N it needs the state at its start, so the highlighter keeps that state every `STRIDE`
//! lines (`checkpoints`): a few hundred entries for a document of tens of thousands of lines, and a
//! row is coloured by resuming from the checkpoint before it, at most `STRIDE` lines back.

use std::ops::Range;

use super::document::Document;
use crate::syntax::{self, Kind, State, Syntax};

/// Lines between two checkpoints.
pub const STRIDE: usize = 256;

/// What a row needs to be drawn coloured, and to know whether what was drawn is still right.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The tokenizer's state at the start of the line. The same text colours differently inside a
    /// fence, so this belongs in whatever identifies a cached row.
    pub start: State,
    pub spans: Vec<(Range<usize>, Kind)>,
}

pub struct Highlighter {
    syntax: Syntax,
    /// `checkpoints[k]` is the state at the start of line `k * STRIDE`.
    checkpoints: Vec<State>,
}

impl Highlighter {
    pub fn new(syntax: Syntax) -> Highlighter {
        Highlighter {
            syntax,
            checkpoints: vec![State::default()],
        }
    }

    pub fn syntax(&self) -> Syntax {
        self.syntax
    }

    pub fn set_syntax(&mut self, syntax: Syntax) {
        if syntax != self.syntax {
            self.syntax = syntax;
            self.checkpoints.truncate(1);
        }
    }

    pub fn checkpoints(&self) -> usize {
        self.checkpoints.len()
    }

    /// The rows `range` of `doc` (clamped to the lines that exist), coloured. Only the lines from the
    /// checkpoint before `range` to its end are tokenized.
    pub fn rows(&mut self, doc: &Document, range: Range<usize>) -> Vec<Row> {
        if let Some(line) = doc.take_dirty_from() {
            // a line's start state depends only on the lines above it
            self.checkpoints.truncate(line / STRIDE + 1);
        }
        let end = range.end.min(doc.line_count());
        if range.start >= end {
            return Vec::new();
        }
        let block = (range.start / STRIDE).min((doc.line_count() - 1) / STRIDE);
        while self.checkpoints.len() <= block {
            let from = (self.checkpoints.len() - 1) * STRIDE;
            let mut state = self.checkpoints[self.checkpoints.len() - 1];
            for index in from..from + STRIDE {
                syntax::tokens(self.syntax, &mut state, doc.line(index).unwrap_or(""));
            }
            self.checkpoints.push(state);
        }
        let mut state = self.checkpoints[block];
        let mut rows = Vec::with_capacity(end - range.start);
        for index in block * STRIDE..end {
            let start = state;
            let spans = syntax::tokens(self.syntax, &mut state, doc.line(index).unwrap_or(""));
            if index >= range.start {
                rows.push(Row { start, spans });
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code_view::document::Position;

    fn doc(text: &str) -> Document {
        Document::from_text(text)
    }

    /// Every row coloured by one pass from the top: what the highlighter must agree with.
    fn reference(doc: &Document, syntax: Syntax) -> Vec<Row> {
        let mut state = State::default();
        (0..doc.line_count())
            .map(|i| {
                let start = state;
                let spans = syntax::tokens(syntax, &mut state, doc.line(i).unwrap());
                Row { start, spans }
            })
            .collect()
    }

    fn markdown_with_a_fence_on_line_5(lines: usize) -> Document {
        let text: Vec<String> = (0..lines)
            .map(|i| match i {
                5 => "```".to_string(),
                _ => format!("# line {i} \"x\" 12"),
            })
            .collect();
        doc(&text.join("\n"))
    }

    #[test]
    fn plain_text_has_no_colours() {
        let d = doc("a = 1\n# not a comment");
        let rows = Highlighter::new(Syntax::Plain).rows(&d, 0..2);
        assert!(rows.iter().all(|r| r.spans.is_empty()));
    }

    #[test]
    fn rows_are_the_ones_asked_for_and_agree_with_a_full_pass() {
        let d = doc("[a]\nkey = \"v\" # c\nn = 12\nz = true");
        let mut h = Highlighter::new(Syntax::Toml);
        assert_eq!(h.rows(&d, 1..3), reference(&d, Syntax::Toml)[1..3]);
    }

    #[test]
    fn a_state_opened_above_the_range_reaches_the_rows_in_it() {
        let d = doc("a = \"\"\"\ntext = 1\nmore\n\"\"\"\nb = 2");
        let mut h = Highlighter::new(Syntax::Toml);
        let rows = h.rows(&d, 2..3);
        assert_eq!(rows, reference(&d, Syntax::Toml)[2..3]);
        assert_ne!(
            rows[0].start,
            State::default(),
            "line 2 is inside the multi-line string"
        );
    }

    #[test]
    fn far_rows_resume_from_a_checkpoint_and_agree_with_a_full_pass() {
        let d = markdown_with_a_fence_on_line_5(2_000);
        let mut h = Highlighter::new(Syntax::Markdown);
        assert_eq!(h.rows(&d, 1_500..1_560), reference(&d, Syntax::Markdown)[1_500..1_560]);
    }

    #[test]
    fn checkpoints_are_one_per_stride_so_memory_does_not_follow_the_document() {
        let d = markdown_with_a_fence_on_line_5(50_000);
        let mut h = Highlighter::new(Syntax::Markdown);
        h.rows(&d, 49_000..49_050);
        assert_eq!(h.checkpoints(), 49_000 / STRIDE + 1);
        assert!(h.checkpoints() <= 50_000 / STRIDE + 1);
    }

    #[test]
    fn rows_near_the_top_need_no_scan() {
        let d = markdown_with_a_fence_on_line_5(50_000);
        let mut h = Highlighter::new(Syntax::Markdown);
        h.rows(&d, 0..50);
        assert_eq!(h.checkpoints(), 1);
    }

    #[test]
    fn an_edit_above_makes_the_rows_below_follow_it() {
        let mut d = markdown_with_a_fence_on_line_5(2_000);
        let mut h = Highlighter::new(Syntax::Markdown);
        h.rows(&d, 1_500..1_520);
        // closing the fence on line 7 ends the code block that ran to the end of the file
        d.insert_str(Position::new(7, 0), "```\n");
        assert_eq!(h.rows(&d, 1_500..1_520), reference(&d, Syntax::Markdown)[1_500..1_520]);
    }

    #[test]
    fn an_edit_below_keeps_the_checkpoints_above_it() {
        let mut d = markdown_with_a_fence_on_line_5(2_000);
        let mut h = Highlighter::new(Syntax::Markdown);
        h.rows(&d, 1_500..1_520);
        let before = h.checkpoints();
        d.insert_str(Position::new(1_000, 0), "x");
        h.rows(&d, 0..10);
        assert_eq!(before, 1_500 / STRIDE + 1);
        assert_eq!(
            h.checkpoints(),
            1_000 / STRIDE + 1,
            "those at or above line 1000 are gone, the rest stay"
        );
        assert_eq!(h.rows(&d, 1_500..1_520), reference(&d, Syntax::Markdown)[1_500..1_520]);
    }

    #[test]
    fn changing_the_syntax_recolours_everything() {
        let d = doc("key = 1");
        let mut h = Highlighter::new(Syntax::Plain);
        assert!(h.rows(&d, 0..1)[0].spans.is_empty());
        h.set_syntax(Syntax::Toml);
        assert!(!h.rows(&d, 0..1)[0].spans.is_empty());
    }

    #[test]
    fn a_range_past_the_end_is_clamped() {
        let d = doc("a\nb");
        let mut h = Highlighter::new(Syntax::Toml);
        assert_eq!(h.rows(&d, 1..50).len(), 1);
        assert!(h.rows(&d, 5..9).is_empty());
    }
}
