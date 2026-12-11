use iced::widget::{Space, button, container, row, text};
use iced::{Alignment, Element, Length, border};

use crate::app::Message;
use crate::buffer::Buffer;
use crate::i18n::{self, Key, Lang};
use crate::ui::theme::Palette;

pub const HEIGHT: f32 = 24.0;

pub fn view<'a>(buffer: &'a Buffer, notice: Option<&'a str>, p: &Palette, lang: Lang) -> Element<'a, Message> {
    let p = *p;
    let (line, column) = position(buffer);
    let mut bar = row![link(
        i18n::text(lang, Key::Palette),
        Message::OpenPalette,
        &p,
        p.accent_text
    )]
    .align_y(Alignment::Center);
    if let Some(notice) = notice {
        bar = bar.push(
            text(notice)
                .size(12)
                .color(if is_error(notice) { p.error } else { p.dim }),
        );
    }
    bar = bar.push(sep(&p)).push(Space::new().width(Length::Fill));
    if buffer.read_only {
        bar = bar.push(text(i18n::text(lang, Key::ReadOnly)).size(12).color(p.accent_text));
    }
    bar = bar
        .push(sep(&p))
        .push(link(buffer.encoding.name(), Message::PickEncoding, &p, p.dim))
        .push(sep(&p))
        .push(text(buffer.eol.label()).size(12).color(p.dim))
        .push(sep(&p))
        .push(link(buffer.syntax.name(), Message::PickSyntax, &p, p.fg))
        .push(sep(&p))
        .push(text(format!("Ln {}, Col {}", line, column)).size(12).color(p.dim));
    container(bar.spacing(14).padding([0, 12]))
        .height(HEIGHT)
        .center_y(HEIGHT)
        .style(move |_| container::Style {
            background: Some(p.surface.into()),
            border: p.edge(),
            ..container::Style::default()
        })
        .into()
}

/// The cursor's line and column as a person counts them, from 1; the column counts characters as
/// the cursor steps over them, not bytes.
fn position(buffer: &Buffer) -> (usize, usize) {
    use unicode_segmentation::UnicodeSegmentation;
    let at = buffer.content.cursor();
    let before = buffer.content.document().line(at.line).map_or("", |l| &l[..at.col]);
    (at.line + 1, before.graphemes(true).count() + 1)
}

/// Every notice is a failure except the count after a replace-all, which starts with a number.
fn is_error(notice: &str) -> bool {
    !notice.starts_with(|c: char| c.is_ascii_digit())
}

/// A 1px vertical divider between status items.
fn sep<'a>(p: &Palette) -> Element<'a, Message> {
    let color = p.border;
    container(Space::new().width(1.0).height(14.0))
        .style(move |_| container::Style {
            background: Some(color.into()),
            ..container::Style::default()
        })
        .into()
}

fn link<'a>(label: &'a str, message: Message, p: &Palette, color: iced::Color) -> Element<'a, Message> {
    let p = *p;
    button(text(label).size(12))
        .padding([0, 4])
        .on_press(message)
        .style(move |_, status| button::Style {
            background: (status != button::Status::Active).then(|| p.hover.into()),
            text_color: if status == button::Status::Active { color } else { p.fg },
            border: border::rounded(0),
            ..button::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::code_view::{Action, Motion};

    #[test]
    fn failures_are_errors_and_the_replace_count_is_not() {
        assert!(is_error("No se pudo guardar a.txt: permiso denegado"));
        assert!(is_error("Archivo binario en solo lectura: no se puede guardar"));
        assert!(!is_error("3 reemplazos"));
    }

    #[test]
    fn the_column_counts_characters_not_bytes() {
        let mut b = Buffer::from_bytes("x.txt".into(), "añ日b\nx".as_bytes());
        assert_eq!(position(&b), (1, 1));
        for _ in 0..3 {
            b.content.perform(Action::Move {
                motion: Motion::Right,
                select: false,
            });
        }
        assert_eq!(position(&b), (1, 4), "after a, ñ and 日");
        b.content.perform(Action::Move {
            motion: Motion::Down,
            select: false,
        });
        assert_eq!(position(&b).0, 2);
    }
}
