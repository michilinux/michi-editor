use iced::widget::{Id, row, scrollable, text, text_editor};
use iced::{Alignment, Element, Font, Length, Pixels, border, widget::text::LineHeight};

use crate::app::Message;
use crate::buffer::Buffer;
use crate::ui::highlight::{self, SyntaxHighlighter};
use crate::ui::theme::Palette;
use iced::advanced::text::highlighter::Format;

pub const FONT_SIZE: f32 = 14.0;
pub const LINE_HEIGHT: f32 = 20.0;
/// Space around the text, inside the scrolled area.
pub const PAD: f32 = 12.0;
const SCROLLBAR: f32 = 6.0;
/// A monospace glyph's width at `FONT_SIZE`; the editor has no horizontal extent of its own, so its
/// width is the longest line times this.
const CHAR_WIDTH: f32 = FONT_SIZE * 0.6;

pub fn scroll_id() -> Id {
    Id::new("editor-scroll")
}

#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub gutter: bool,
    pub wrap: bool,
    pub font: Font,
}

/// Where to scroll so the cursor's line is visible, or `None` if it already is.
pub fn follow_target(line: usize, top: f32, height: f32) -> Option<f32> {
    let line_top = line as f32 * LINE_HEIGHT;
    if line_top < top {
        Some(line_top)
    } else if PAD + line_top + LINE_HEIGHT + PAD > top + height {
        Some(PAD + line_top + LINE_HEIGHT + PAD - height)
    } else {
        None
    }
}

/// Width of the line-number column for a file with `lines` lines.
pub fn gutter_width(lines: usize) -> f32 {
    let digits = lines.to_string().len().max(2);
    digits as f32 * CHAR_WIDTH + 2.0 * PAD
}

pub fn view<'a>(buffer: &'a Buffer, s: Settings, viewport_width: f32, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    let editor = text_editor(&buffer.content)
        .highlight_with::<SyntaxHighlighter>(
            highlight::Settings {
                syntax: buffer.syntax,
                palette: p,
            },
            |color, _| Format {
                color: Some(*color),
                font: None,
            },
        )
        .font(s.font)
        .size(FONT_SIZE)
        .line_height(LineHeight::Absolute(Pixels(LINE_HEIGHT)))
        .on_action(Message::Edit)
        .style(move |_, _| text_editor::Style {
            background: p.bg.into(),
            border: iced::Border { width: 0.0, ..p.edge() },
            placeholder: p.dim,
            value: p.fg,
            selection: p.selection,
        });

    // With wrapping the visual line count is unknown here, so the editor scrolls itself and has
    // no gutter or thin scrollbar; see the ledger.
    if s.wrap {
        return editor
            .height(Length::Fill)
            .padding(PAD)
            .wrapping(text::Wrapping::WordOrGlyph)
            .into();
    }

    let lines = buffer.content.line_count();
    let mut body = row![].align_y(Alignment::Start);
    if s.gutter {
        let numbers = (1..=lines).map(|n| n.to_string()).collect::<Vec<_>>().join("\n");
        body = body.push(
            text(numbers)
                .font(s.font)
                .size(FONT_SIZE)
                .line_height(LineHeight::Absolute(Pixels(LINE_HEIGHT)))
                .color(p.dim)
                .align_x(iced::alignment::Horizontal::Right)
                .width(gutter_width(lines)),
        );
    }
    let longest = buffer
        .content
        .lines()
        .map(|l| l.text.chars().count())
        .max()
        .unwrap_or(0);
    let gutter = if s.gutter { gutter_width(lines) } else { 0.0 };
    // At least the visible width, so a click right of a short line still lands in the editor.
    let width = ((longest + 1) as f32 * CHAR_WIDTH).max(viewport_width - gutter - 2.0 * PAD);
    body = body.push(editor.height(Length::Shrink).width(Pixels(width)).padding(0));

    scrollable(iced::widget::container(body).padding(PAD))
        .id(scroll_id())
        .width(Length::Fill)
        .height(Length::Fill)
        .direction(scrollable::Direction::Both {
            vertical: scrollable::Scrollbar::new()
                .width(SCROLLBAR)
                .scroller_width(SCROLLBAR)
                .margin(0),
            horizontal: scrollable::Scrollbar::new()
                .width(SCROLLBAR)
                .scroller_width(SCROLLBAR)
                .margin(0),
        })
        .on_scroll(|v| Message::Scrolled {
            y: v.absolute_offset().y,
            width: v.bounds().width,
            height: v.bounds().height,
        })
        .style(move |_, status| thin(&p, status))
        .into()
}

/// The rail is invisible until the pointer is over the editor.
fn thin(p: &Palette, status: scrollable::Status) -> scrollable::Style {
    let shown = !matches!(status, scrollable::Status::Active { .. });
    let rail = scrollable::Rail {
        background: None,
        border: border::rounded(0),
        scroller: scrollable::Scroller {
            background: if shown { p.border } else { iced::Color::TRANSPARENT }.into(),
            border: border::rounded(0),
        },
    };
    scrollable::Style {
        container: iced::widget::container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: p.bg.into(),
            border: border::rounded(0),
            shadow: iced::Shadow::default(),
            icon: p.dim,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visible_line_needs_no_scroll() {
        assert_eq!(follow_target(3, 0.0, 400.0), None);
    }

    #[test]
    fn a_line_above_the_view_scrolls_up_to_it() {
        assert_eq!(follow_target(2, 300.0, 400.0), Some(2.0 * LINE_HEIGHT));
    }

    #[test]
    fn a_line_below_the_view_scrolls_it_to_the_bottom_edge() {
        let target = follow_target(100, 0.0, 400.0).unwrap();
        assert_eq!(target, PAD + 101.0 * LINE_HEIGHT + PAD - 400.0);
    }

    #[test]
    fn the_gutter_grows_with_the_digit_count() {
        assert!(gutter_width(1000) > gutter_width(99));
        assert_eq!(gutter_width(5), gutter_width(9));
    }
}
