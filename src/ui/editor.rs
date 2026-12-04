use iced::widget::{Id, Space, row, scrollable, text, text_editor};
use iced::{Alignment, Element, Font, Length, Pixels, Size, border, widget::text::LineHeight};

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
pub const CHAR_WIDTH: f32 = FONT_SIZE * 0.6;

pub fn scroll_id() -> Id {
    Id::new("editor-scroll")
}

#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub gutter: bool,
    pub wrap: bool,
    pub font: Font,
}

/// The line-number column: a number per line, and blank rows under it for the rows a wrapped line
/// takes beyond the first.
pub fn gutter_numbers(lines: impl Iterator<Item = String>, cols: Option<usize>) -> String {
    let mut out = String::new();
    for (i, line) in lines.enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&(i + 1).to_string());
        let rows = cols.map_or(1, |c| display_cols(&line).div_ceil(c).max(1));
        out.extend(std::iter::repeat_n('\n', rows - 1));
    }
    out
}

/// The screen row of the cursor when lines wrap every `cols` columns: each line takes as many rows
/// as it needs, and the cursor sits `col` bytes into line `line`.
// ponytail: counts columns, not words, so word wrap makes this a few rows short on long texts.
pub fn visual_row<'a>(lines: impl Iterator<Item = &'a str>, line: usize, col: usize, cols: usize) -> usize {
    let cols = cols.max(1);
    let mut row = 0;
    for (i, text) in lines.enumerate() {
        if i == line {
            return row + text.get(..col).map_or(0, display_cols) / cols;
        }
        row += display_cols(text).div_ceil(cols).max(1);
    }
    row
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

/// Columns `line` spans on screen: a tab runs to the next multiple of 8 and CJK or emoji take two.
// ponytail: a hand-made table of the wide ranges instead of the unicode-width crate.
pub fn display_cols(line: &str) -> usize {
    line.chars().fold(0, |col, c| match c as u32 {
        9 => col + 8 - col % 8,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD => col + 2,
        _ => col + 1,
    })
}

/// Width and minimum height of the text area: as wide as the longest line, but never smaller than
/// the viewport, so a click anywhere in an empty or short file still lands in the editor.
fn body_extent(longest_cols: usize, gutter: f32, view: Size) -> (f32, f32) {
    let width = ((longest_cols + 1) as f32 * CHAR_WIDTH).max(view.width - gutter - 2.0 * PAD);
    (width, (view.height - 2.0 * PAD).max(0.0))
}

/// Where to scroll sideways so the cursor, `x` pixels into the content, stays visible.
pub fn follow_x(x: f32, left: f32, width: f32) -> Option<f32> {
    if x < left {
        Some((x - PAD).max(0.0))
    } else if x + CHAR_WIDTH + PAD > left + width {
        Some(x + CHAR_WIDTH + PAD - width)
    } else {
        None
    }
}

/// Tab types four spaces. Ctrl+Tab is left for switching tabs, everything else is iced's default.
fn tab_binding(press: text_editor::KeyPress) -> Option<text_editor::Binding<Message>> {
    use iced::keyboard::{Key, key::Named};
    if press.key != Key::Named(Named::Tab) {
        return text_editor::Binding::from_key_press(press);
    }
    let focused = matches!(press.status, text_editor::Status::Focused { .. });
    (focused && !press.modifiers.command() && !press.modifiers.shift())
        .then(|| text_editor::Binding::Sequence(vec![text_editor::Binding::Insert(' '); 4]))
}

/// Empty space between the line numbers and the text.
const GUTTER_GAP: f32 = 16.0;

fn digits(lines: usize) -> usize {
    lines.to_string().len().max(2)
}

/// Width of the line-number column for a file with `lines` lines.
pub fn gutter_width(lines: usize) -> f32 {
    digits(lines) as f32 * CHAR_WIDTH + GUTTER_GAP
}

/// The editor sized to the space it is given, which only `responsive` knows.
pub fn view<'a>(buffer: &'a Buffer, s: Settings, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    iced::widget::container(iced::widget::responsive(move |size| build(buffer, s, p, size)))
        .style(move |_| iced::widget::container::Style {
            background: Some(p.bg.into()),
            ..Default::default()
        })
        .into()
}

fn build<'a>(buffer: &'a Buffer, s: Settings, p: Palette, size: Size) -> Element<'a, Message> {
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
        .key_binding(tab_binding)
        .style(move |_, _| text_editor::Style {
            background: p.bg.into(),
            border: iced::Border { width: 0.0, ..p.edge() },
            placeholder: p.dim,
            value: p.fg,
            selection: p.selection,
        });

    let lines = buffer.content.line_count();
    let mut body = row![].align_y(Alignment::Start);
    let gutter_on = s.gutter;
    // Text columns per row when lines wrap, so the numbers can skip a row per continuation.
    let wrap_cols = s.wrap.then(|| {
        let text_width = size.width - 2.0 * PAD - gutter_width(lines);
        ((text_width / CHAR_WIDTH) as usize).max(1)
    });
    if gutter_on {
        let numbers = gutter_numbers(buffer.content.lines().map(|l| l.text.to_string()), wrap_cols);
        body = body.push(
            text(numbers)
                .font(s.font)
                .size(FONT_SIZE)
                .line_height(LineHeight::Absolute(Pixels(LINE_HEIGHT)))
                .color(p.dim)
                .align_x(iced::alignment::Horizontal::Right)
                .width(digits(lines) as f32 * CHAR_WIDTH),
        );
        body = body.push(Space::new().width(GUTTER_GAP));
    }
    let longest = buffer.content.lines().map(|l| display_cols(&l.text)).max().unwrap_or(0);
    let gutter = if gutter_on { gutter_width(lines) } else { 0.0 };
    // At least the visible width, so a click right of a short line still lands in the editor.
    let (width, min_height) = body_extent(longest, gutter, size);
    let editor = editor.height(Length::Shrink).min_height(min_height).padding(0);
    body = body.push(if s.wrap {
        // The editor is as wide as the viewport and its text wraps there.
        editor
            .width(Pixels(wrap_cols.map_or(0.0, |c| c as f32 * CHAR_WIDTH) + 1.0))
            .wrapping(text::Wrapping::Glyph)
    } else {
        editor.width(Pixels(width)).wrapping(text::Wrapping::None)
    });

    scrollable(
        iced::widget::container(body)
            .padding(PAD)
            .width(Length::Fill)
            .style(move |_| iced::widget::container::Style {
                background: Some(p.bg.into()),
                ..Default::default()
            }),
    )
    .id(scroll_id())
    .width(Length::Fill)
    .height(Length::Fill)
    .direction(if s.wrap {
        scrollable::Direction::Vertical(rail())
    } else {
        scrollable::Direction::Both {
            vertical: rail(),
            horizontal: rail(),
        }
    })
    .on_scroll(|v| Message::Scrolled {
        x: v.absolute_offset().x,
        y: v.absolute_offset().y,
        width: v.bounds().width,
        height: v.bounds().height,
    })
    .style(move |_, status| thin(&p, status))
    .into()
}

fn rail() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new()
        .width(SCROLLBAR)
        .scroller_width(SCROLLBAR)
        .margin(0)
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

    #[test]
    fn tabs_and_wide_characters_take_more_columns() {
        assert_eq!(display_cols("abc"), 3);
        assert_eq!(display_cols("\t\tfoo"), 19);
        assert_eq!(display_cols("a\tb"), 9);
        assert_eq!(display_cols("日本"), 4);
    }

    #[test]
    fn an_empty_file_still_fills_the_whole_viewport() {
        let (width, min_height) = body_extent(0, 0.0, Size::new(800.0, 500.0));
        assert_eq!(width, 800.0 - 2.0 * PAD);
        assert_eq!(min_height, 500.0 - 2.0 * PAD);
    }

    #[test]
    fn a_long_line_widens_the_editor_past_the_viewport() {
        let (width, _) = body_extent(200, 0.0, Size::new(800.0, 500.0));
        assert_eq!(width, 201.0 * CHAR_WIDTH);
    }

    #[test]
    fn the_view_follows_the_cursor_sideways() {
        assert_eq!(follow_x(100.0, 0.0, 400.0), None);
        assert_eq!(follow_x(900.0, 0.0, 400.0), Some(900.0 + CHAR_WIDTH + PAD - 400.0));
        assert_eq!(follow_x(50.0, 300.0, 400.0), Some(50.0 - PAD));
    }

    #[test]
    fn tab_inserts_four_spaces_but_ctrl_tab_is_left_alone() {
        use iced::keyboard::{
            Key, Modifiers,
            key::{Code, Named, Physical},
        };
        let press = |modifiers| text_editor::KeyPress {
            key: Key::Named(Named::Tab),
            modified_key: Key::Named(Named::Tab),
            physical_key: Physical::Code(Code::Tab),
            modifiers,
            text: Some("\t".into()),
            status: text_editor::Status::Focused { is_hovered: false },
        };
        assert!(matches!(
            tab_binding(press(Modifiers::empty())),
            Some(text_editor::Binding::Sequence(v)) if v.len() == 4
        ));
        assert!(tab_binding(press(Modifiers::COMMAND)).is_none());
    }

    #[test]
    fn wrapped_lines_take_several_rows() {
        let text = ["abcdefghij", "ab"];
        assert_eq!(visual_row(text.into_iter(), 0, 9, 4), 2);
        assert_eq!(visual_row(text.into_iter(), 1, 0, 4), 3);
    }

    #[test]
    fn a_wrapped_line_leaves_blank_rows_in_the_gutter() {
        let lines = || ["abcdefghij".to_string(), "ab".to_string()].into_iter();
        assert_eq!(gutter_numbers(lines(), None), "1\n2");
        assert_eq!(gutter_numbers(lines(), Some(4)), "1\n\n\n2");
    }
}
