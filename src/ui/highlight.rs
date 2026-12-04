use std::ops::Range;

use iced::Color;
use iced::advanced::text::Highlighter;

use crate::syntax::{self, Syntax};
use crate::ui::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub syntax: Syntax,
    pub palette: Palette,
}

/// Feeds the editor's lines through `syntax::tokens`, remembering the state each line started in
/// so a change to line N resumes from N rather than from the top.
pub struct SyntaxHighlighter {
    settings: Settings,
    /// `starts[i]` is the tokenizer state at the start of line `i`.
    starts: Vec<syntax::State>,
    current: usize,
}

impl Highlighter for SyntaxHighlighter {
    type Settings = Settings;
    type Highlight = Color;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Color)>;

    fn new(settings: &Settings) -> Self {
        SyntaxHighlighter {
            settings: *settings,
            starts: vec![syntax::State::default()],
            current: 0,
        }
    }

    fn update(&mut self, new_settings: &Settings) {
        self.settings = *new_settings;
        self.starts.truncate(1);
        self.current = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.starts.truncate(line + 1);
        self.current = line.min(self.starts.len() - 1);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let mut state = self.starts.get(self.current).copied().unwrap_or_default();
        let spans = syntax::tokens(self.settings.syntax, &mut state, line)
            .into_iter()
            .map(|(range, kind)| (range, self.settings.palette.kind_color(kind)))
            .collect::<Vec<_>>();
        self.starts.truncate(self.current + 1);
        self.starts.push(state);
        self.current += 1;
        spans.into_iter()
    }

    fn current_line(&self) -> usize {
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::Variant;

    fn highlighter(syntax: Syntax) -> SyntaxHighlighter {
        SyntaxHighlighter::new(&Settings {
            syntax,
            palette: Palette::of(Variant::Dark),
        })
    }

    fn spans(h: &mut SyntaxHighlighter, line: &str) -> usize {
        h.highlight_line(line).count()
    }

    #[test]
    fn state_carries_to_the_next_line() {
        let mut h = highlighter(Syntax::Markdown);
        spans(&mut h, "```");
        assert_eq!(spans(&mut h, "# inside a fence"), 1);
        assert_eq!(h.current_line(), 2);
    }

    #[test]
    fn changing_a_line_resumes_from_its_own_start_state() {
        let mut h = highlighter(Syntax::Markdown);
        spans(&mut h, "```");
        spans(&mut h, "code");
        h.change_line(0);
        // Line 0 starts outside a fence again, so "```" opens one for the line after it.
        spans(&mut h, "plain");
        assert_eq!(spans(&mut h, "# heading"), 1);
        assert_eq!(h.current_line(), 2);
    }
}
