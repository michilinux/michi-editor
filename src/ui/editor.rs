use iced::widget::{Id, scrollable};
use iced::{Element, Font, Length, border};

use crate::app::Message;
use crate::buffer::Buffer;
use crate::ui::code_view::{CodeView, Style, widget::PAD as VIEW_PAD};
use crate::ui::theme::Palette;

pub const FONT_SIZE: f32 = 15.0;
pub const LINE_HEIGHT: f32 = 21.0;
/// Space around the text, inside the scrolled area.
pub const PAD: f32 = VIEW_PAD;
const SCROLLBAR: f32 = 8.0;
/// A monospace glyph's width at `FONT_SIZE`, for placing the scroll; the widget measures the real one.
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

/// Where to scroll so a row is visible, or `None` if it already is.
pub fn follow_target(row: usize, top: f32, height: f32) -> Option<f32> {
    let row_top = row as f32 * LINE_HEIGHT;
    if row_top < top {
        Some(row_top)
    } else if PAD + row_top + LINE_HEIGHT + PAD > top + height {
        Some(PAD + row_top + LINE_HEIGHT + PAD - height)
    } else {
        None
    }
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

pub fn style(p: &Palette) -> Style {
    Style {
        text: p.fg,
        cursor: p.accent,
        selection: p.selection,
        gutter_text: p.gutter,
        gutter_background: p.surface,
        kinds: p.kind_colors(),
    }
}

/// `keys` says whether the text has the focus: when a palette or a find bar is open, it does not take
/// the key presses.
pub fn view<'a>(buffer: &'a Buffer, s: Settings, p: &Palette, keys: bool) -> Element<'a, Message> {
    let p = *p;
    let code = CodeView::new(
        &buffer.content,
        s.font,
        FONT_SIZE,
        LINE_HEIGHT,
        style(&p),
        Message::Edit,
    )
    .syntax(buffer.syntax)
    .wrap(s.wrap)
    .gutter(s.gutter)
    .accepts_keys(keys)
    .on_context_menu(Message::ContextOpen);
    iced::widget::container(
        scrollable(code)
            .id(scroll_id())
            .width(Length::Fill)
            .height(Length::Fill)
            .direction(if s.wrap {
                // the bar takes its own strip instead of floating over the end of the rows
                scrollable::Direction::Vertical(rail().spacing(4))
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
            .style(move |_, status| thin(&p, status)),
    )
    .style(move |_| iced::widget::container::Style {
        background: Some(p.bg.into()),
        ..Default::default()
    })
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
    fn a_visible_row_needs_no_scroll() {
        assert_eq!(follow_target(3, 0.0, 400.0), None);
    }

    #[test]
    fn a_row_above_the_view_scrolls_up_to_it() {
        assert_eq!(follow_target(2, 300.0, 400.0), Some(2.0 * LINE_HEIGHT));
    }

    #[test]
    fn a_row_below_the_view_scrolls_it_to_the_bottom_edge() {
        let target = follow_target(100, 0.0, 400.0).unwrap();
        assert_eq!(target, PAD + 101.0 * LINE_HEIGHT + PAD - 400.0);
    }

    #[test]
    fn the_view_follows_the_cursor_sideways() {
        assert_eq!(follow_x(100.0, 0.0, 400.0), None);
        assert_eq!(follow_x(900.0, 0.0, 400.0), Some(900.0 + CHAR_WIDTH + PAD - 400.0));
        assert_eq!(follow_x(50.0, 300.0, 400.0), Some(50.0 - PAD));
    }

    #[test]
    fn the_style_follows_the_theme() {
        use crate::ui::theme::Variant;
        let dark = style(&Palette::of(Variant::Dark));
        let light = style(&Palette::of(Variant::Light));
        assert_ne!(dark.text, light.text);
        assert_ne!(dark.kinds, light.kinds);
        assert_eq!(dark.gutter_background, Palette::of(Variant::Dark).surface);
    }
}
