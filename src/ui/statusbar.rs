use iced::widget::svg::{self, Svg};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, border};

use crate::app::Message;
use crate::buffer::Buffer;
use crate::i18n::{self, Key, Lang};
use crate::ui::theme::Palette;

pub const HEIGHT: f32 = 26.0;

pub fn view<'a>(buffer: &'a Buffer, notice: Option<&'a str>, p: &Palette, lang: Lang) -> Element<'a, Message> {
    let p = *p;
    let (line, column) = position(buffer);
    let mut bar = row![link(
        Some(include_bytes!("../../assets/ui/command.svg")),
        i18n::text(lang, Key::Palette),
        Message::OpenPalette,
        &p,
    )]
    .align_y(Alignment::Center);
    if let Some(notice) = notice {
        bar = bar.push(
            text(notice)
                .size(13)
                .color(if is_error(notice) { p.error } else { p.secondary }),
        );
    }
    bar = bar.push(Space::new().width(Length::Fill));
    if buffer.read_only {
        bar = bar.push(text(i18n::text(lang, Key::ReadOnly)).size(13).color(p.accent_text));
    }
    bar = bar
        .push(link(None, buffer.encoding.name(), Message::PickEncoding, &p))
        .push(text(buffer.eol.label()).size(13).color(p.faint))
        .push(link(None, buffer.syntax.name(), Message::PickSyntax, &p))
        // Monospace keeps every digit the same width, so the counter does not jitter as it changes.
        .push(
            text(format!("Ln {}, Col {}", line, column))
                .size(13)
                .font(iced::Font::MONOSPACE)
                .color(p.faint),
        );
    column![
        container(Space::new().height(1.0))
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(p.border.into()),
                ..container::Style::default()
            }),
        container(bar.spacing(16).padding([0, 12]))
            .height(HEIGHT - 1.0)
            .center_y(HEIGHT - 1.0)
            .style(move |_| container::Style {
                background: Some(p.bg.into()),
                ..container::Style::default()
            }),
    ]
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

/// A quiet status item that is a 4px pill on hover, with an optional leading icon.
fn link<'a>(icon: Option<&'static [u8]>, label: &'a str, message: Message, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    let mut content = row![].spacing(6).align_y(Alignment::Center);
    if let Some(icon) = icon {
        content = content.push(
            Svg::new(svg::Handle::from_memory(icon))
                .width(14)
                .height(14)
                .style(move |_, _| svg::Style {
                    color: Some(p.secondary),
                }),
        );
    }
    button(content.push(text(label).size(13)))
        .padding([2, 6])
        .on_press(message)
        .style(move |_, status| button::Style {
            background: (status != button::Status::Active).then(|| p.hover.into()),
            text_color: if status == button::Status::Active {
                p.secondary
            } else {
                p.fg
            },
            border: border::rounded(4),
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
