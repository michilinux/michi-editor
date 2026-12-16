use iced::font::Weight;
use iced::widget::svg::{self, Svg};
use iced::widget::{Space, button, column, container, mouse_area, opaque, row, stack, text};
use iced::{Alignment, Element, Length, border};

use crate::app::{Message, ui_font};
use crate::i18n::{self, Key, Lang};
use crate::ui::theme::Palette;

const WIDTH: f32 = 400.0;

/// The "About" modal, over the same kind of scrim as the palette.
pub fn view<'a>(p: &Palette, lang: Lang) -> Element<'a, Message> {
    let p = *p;
    let close = button(text(i18n::text(lang, Key::Close)).size(13).color(p.fg))
        .padding([6, 16])
        .on_press(Message::AboutClose)
        .style(move |_, status| button::Style {
            background: Some(
                if status == button::Status::Active {
                    p.elevated
                } else {
                    p.hover
                }
                .into(),
            ),
            text_color: p.fg,
            border: p.rounded(6.0),
            ..button::Style::default()
        });
    let badge = container(
        text(format!("v{}", env!("CARGO_PKG_VERSION")))
            .size(11)
            .color(p.accent_text),
    )
    .padding([2, 8])
    .style(move |_| container::Style {
        background: Some(iced::Color { a: 0.14, ..p.accent }.into()),
        border: border::rounded(999),
        ..container::Style::default()
    });
    let title = row![
        text("michi-editor")
            .size(16)
            .font(iced::Font {
                weight: Weight::Bold,
                ..ui_font()
            })
            .color(p.fg),
        badge
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let link = row![
        Svg::new(svg::Handle::from_memory(
            include_bytes!("../../assets/ui/link.svg").as_slice()
        ))
        .width(13)
        .height(13)
        .style(move |_, _| svg::Style { color: Some(p.faint) }),
        text("github.com/michilinux/michi-editor").size(12).color(p.faint),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let panel = container(
        column![
            Svg::new(svg::Handle::from_memory(
                include_bytes!("../../assets/logo.svg").as_slice()
            ))
            .width(44)
            .height(44),
            title,
            text(i18n::text(lang, Key::Tagline)).size(13).color(p.fg),
            text(i18n::text(lang, Key::Formats)).size(12).color(p.secondary),
            text(i18n::text(lang, Key::License)).size(12).color(p.secondary),
            link,
            Space::new().height(8.0),
            row![Space::new().width(Length::Fill), close],
        ]
        .spacing(6),
    )
    .width(WIDTH)
    .padding(20)
    .style(move |_| container::Style {
        background: Some(p.surface.into()),
        border: p.rounded(10.0),
        shadow: Palette::shadow(),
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
