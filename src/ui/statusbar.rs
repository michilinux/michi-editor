use iced::widget::{Space, button, container, row, text};
use iced::{Alignment, Element, Length, border};

use crate::app::Message;
use crate::buffer::Buffer;
use crate::ui::theme::Palette;

pub const HEIGHT: f32 = 24.0;

pub fn view<'a>(buffer: &'a Buffer, notice: Option<&'a str>, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    let position = buffer.content.cursor().position;
    let mut bar = row![link("Paleta (Ctrl+P)", Message::OpenPalette, &p, p.accent_text)].align_y(Alignment::Center);
    if let Some(notice) = notice {
        bar = bar.push(
            text(notice)
                .size(12)
                .color(if is_error(notice) { p.error } else { p.dim }),
        );
    }
    bar = bar.push(sep(&p)).push(Space::new().width(Length::Fill));
    if buffer.read_only {
        bar = bar.push(text("solo lectura").size(12).color(p.accent_text));
    }
    bar = bar
        .push(sep(&p))
        .push(link(buffer.encoding.name(), Message::PickEncoding, &p, p.dim))
        .push(sep(&p))
        .push(text(buffer.eol.label()).size(12).color(p.dim))
        .push(sep(&p))
        .push(link(buffer.syntax.name(), Message::PickSyntax, &p, p.fg))
        .push(sep(&p))
        .push(
            text(format!("Ln {}, Col {}", position.line + 1, position.column + 1))
                .size(12)
                .color(p.dim),
        );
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

    #[test]
    fn failures_are_errors_and_the_replace_count_is_not() {
        assert!(is_error("No se pudo guardar a.txt: permiso denegado"));
        assert!(is_error("Archivo binario en solo lectura: no se puede guardar"));
        assert!(!is_error("3 reemplazos"));
    }
}
