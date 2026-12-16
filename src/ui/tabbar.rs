use iced::widget::svg::{self, Svg};
use iced::widget::{Space, button, column, container, mouse_area, row, text};
use iced::{Alignment, Element, Length, border};

use crate::app::Message;
use crate::buffer::Buffer;
use crate::i18n::Lang;
use crate::ui::theme::Palette;

pub const HEIGHT: f32 = 40.0;
/// The bar without the 1px line under it.
const BODY: f32 = HEIGHT - 1.0;

pub fn view<'a>(tabs: &'a [Buffer], active: usize, maximized: bool, p: &Palette, lang: Lang) -> Element<'a, Message> {
    let p = *p;
    let mut bar = row![].align_y(Alignment::Center).height(BODY).spacing(2);
    for (i, buffer) in tabs.iter().enumerate() {
        let is_active = i == active;
        let title = text(buffer.title(lang))
            .size(14)
            .color(if is_active { p.fg } else { p.secondary });
        let (marker, color) = if buffer.dirty {
            ("•", p.accent_text)
        } else {
            ("×", p.faint)
        };
        let close = button(container(text(marker).size(14).color(color)).center(Length::Fill))
            .width(18)
            .height(18)
            .padding(0)
            .on_press(Message::CloseTab(i))
            .style(move |_, status| flat(&p, status, 4.0));
        let tab = container(row![title, close].spacing(8).align_y(Alignment::Center))
            .padding([5, 10])
            .style(move |_| container::Style {
                background: is_active.then(|| p.surface.into()),
                border: if is_active { p.rounded(6.0) } else { border::rounded(6) },
                ..container::Style::default()
            });
        bar = bar.push(
            mouse_area(tab)
                .on_press(Message::SelectTab(i))
                .on_middle_press(Message::CloseTab(i)),
        );
    }
    let new = button(container(text("+").size(16).color(p.secondary)).center(Length::Fill))
        .width(26)
        .height(26)
        .padding(0)
        .on_press(Message::NewTab)
        .style(move |_, status| flat(&p, status, 6.0));
    let controls = row![
        control(
            include_bytes!("../../assets/window/michi-minimizar-negra.svg"),
            Message::WindowMinimize,
            &p
        ),
        control(maximize_icon(maximized), Message::WindowMaximize, &p),
        control(
            include_bytes!("../../assets/window/michi-cerrar-negra.svg"),
            Message::WindowClose,
            &p
        ),
    ]
    .spacing(2);
    let strip = container(
        row![
            bar,
            new,
            mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::WindowDrag),
            controls,
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .padding([4, 6])
    .height(BODY)
    .style(move |_| container::Style {
        background: Some(p.bg.into()),
        ..container::Style::default()
    });
    column![strip, hline(&p)].into()
}

/// A 1px horizontal separator.
fn hline<'a>(p: &Palette) -> Element<'a, Message> {
    let c = p.border;
    container(Space::new().height(1.0))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(c.into()),
            ..container::Style::default()
        })
        .into()
}

fn maximize_icon(maximized: bool) -> &'static [u8] {
    if maximized {
        include_bytes!("../../assets/window/michi-restaurar-negra.svg")
    } else {
        include_bytes!("../../assets/window/michi-maximizar-negra.svg")
    }
}

fn control<'a>(icon: &'static [u8], message: Message, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    button(
        container(
            Svg::new(svg::Handle::from_memory(icon))
                .width(14)
                .height(14)
                .style(move |_, _| svg::Style {
                    color: Some(p.secondary),
                }),
        )
        .center(Length::Fill),
    )
    .width(26)
    .height(26)
    .padding(0)
    .on_press(message)
    .style(move |_, status| flat(&p, status, 6.0))
    .into()
}

fn flat(p: &Palette, status: button::Status, radius: f32) -> button::Style {
    button::Style {
        background: (status != button::Status::Active).then(|| p.hover.into()),
        text_color: p.fg,
        border: border::rounded(radius),
        ..button::Style::default()
    }
}
