use iced::widget::svg::{self, Svg};
use iced::widget::{Space, button, column, container, mouse_area, opaque, stack, text};
use iced::{Element, Length};

use crate::app::Message;
use crate::ui::theme::Palette;

const WIDTH: f32 = 380.0;

/// The "About" modal, over the same kind of scrim as the palette.
pub fn view<'a>(p: &Palette) -> Element<'a, Message> {
    let p = *p;
    let close = button(text("Cerrar").size(12).color(p.fg))
        .padding([4, 16])
        .on_press(Message::AboutClose)
        .style(move |_, status| button::Style {
            background: Some(
                if status == button::Status::Active {
                    p.hover
                } else {
                    p.accent_tint
                }
                .into(),
            ),
            text_color: p.fg,
            border: iced::Border {
                color: p.border,
                ..p.edge()
            },
            ..button::Style::default()
        });
    let panel = container(
        column![
            Svg::new(svg::Handle::from_memory(
                include_bytes!("../../assets/logo.svg").as_slice()
            ))
            .width(64)
            .height(64),
            text("michi-editor").size(20).color(p.accent_text),
            text(concat!("Versión ", env!("CARGO_PKG_VERSION")))
                .size(12)
                .color(p.dim),
            Space::new().height(8.0),
            text("Editor de texto plano, ligero y sin ruido, para Michi Linux.")
                .size(13)
                .color(p.fg),
            text("Archivos de configuración (INI/CONF, TOML, JSON, YAML) y Markdown.")
                .size(12)
                .color(p.dim),
            Space::new().height(8.0),
            text("Licencia MIT").size(12).color(p.dim),
            text("github.com/michilinux/michi-editor").size(12).color(p.dim),
            Space::new().height(12.0),
            close,
        ]
        .spacing(4),
    )
    .width(WIDTH)
    .padding(20)
    .style(move |_| container::Style {
        background: Some(p.surface.into()),
        border: iced::Border {
            color: p.accent,
            ..p.edge()
        },
        ..container::Style::default()
    });
    let scrim = container(Space::new().width(Length::Fill).height(Length::Fill)).style(|_| container::Style {
        background: Some(iced::Color::from_rgba8(0, 0, 0, 0.45).into()),
        ..container::Style::default()
    });
    stack![
        opaque(mouse_area(scrim).on_press(Message::AboutClose)),
        container(opaque(panel)).center(Length::Fill)
    ]
    .into()
}
