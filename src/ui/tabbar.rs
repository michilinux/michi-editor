use iced::widget::svg::{self, Svg};
use iced::widget::{Space, button, column, container, mouse_area, row, stack, text};
use iced::{Alignment, Element, Length, border};

use crate::app::Message;
use crate::buffer::Buffer;
use crate::i18n::{self, Key, Lang};
use crate::ui::theme::Palette;

pub const HEIGHT: f32 = 32.0;
/// The tab strip without the 1px line under it.
const BODY: f32 = HEIGHT - 1.0;

pub fn view<'a>(
    tabs: &'a [Buffer],
    active: usize,
    closing: Option<usize>,
    maximized: bool,
    p: &Palette,
    lang: Lang,
) -> Element<'a, Message> {
    let p = *p;
    let mut bar = row![].align_y(Alignment::Center).height(BODY);
    for (i, buffer) in tabs.iter().enumerate() {
        let is_active = i == active;
        let marker = if buffer.dirty { "•" } else { "×" };
        let title = text(buffer.title(lang))
            .size(14)
            .color(if is_active { p.fg } else { p.dim });
        // A tab being closed with unsaved changes asks right there, without a modal.
        let label = if closing == Some(i) {
            row![
                title,
                ask(i18n::text(lang, Key::Save), Message::CloseSave(i), &p),
                ask(i18n::text(lang, Key::Discard), Message::CloseDiscard(i), &p),
                ask(i18n::text(lang, Key::Cancel), Message::CloseCancel, &p),
            ]
        } else {
            row![
                title,
                button(text(marker).size(14).color(p.dim))
                    .padding([0, 4])
                    .on_press(Message::CloseTab(i))
                    .style(move |_, status| flat(&p, status)),
            ]
        }
        .spacing(8)
        .align_y(Alignment::Center);
        let tab = container(label)
            .padding([0, 12])
            .center_y(BODY)
            .style(move |_| container::Style {
                background: Some(if is_active { p.bg } else { p.surface }.into()),
                ..container::Style::default()
            });
        // The 2px active border is a layer over the tab's bottom edge. It is a layer, not a child,
        // because a child that fills the width would make every tab claim the spare space.
        let underline = column![
            Space::new().height(Length::Fill),
            container(Space::new().height(2.0))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: is_active.then(|| p.accent.into()),
                    ..container::Style::default()
                }),
        ];
        let tab = stack![
            mouse_area(tab)
                .on_press(Message::SelectTab(i))
                .on_middle_press(Message::CloseTab(i)),
            underline,
        ];
        bar = bar.push(tab).push(rule(&p));
    }
    let new = button(container(text("+").size(16).color(p.dim)).center_y(Length::Fill))
        .padding([0, 12])
        .height(Length::Fill)
        .on_press(Message::NewTab)
        .style(move |_, status| flat(&p, status));
    let controls = row![
        rule(&p),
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
    ];
    let strip = container(
        row![
            bar,
            new,
            mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::WindowDrag),
            controls,
        ]
        .align_y(Alignment::Center),
    )
    .height(BODY)
    .style(move |_| container::Style {
        background: Some(p.surface.into()),
        ..container::Style::default()
    });
    column![strip, hline(&p)].into()
}

/// A 1px vertical separator.
fn rule<'a>(p: &Palette) -> Element<'a, Message> {
    let c = p.border;
    container(Space::new().width(1.0).height(Length::Fill))
        .style(move |_| container::Style {
            background: Some(c.into()),
            ..container::Style::default()
        })
        .into()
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

fn ask<'a>(label: &'a str, message: Message, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    button(text(label).size(13).color(p.accent_text))
        .padding([0, 4])
        .on_press(message)
        .style(move |_, status| flat(&p, status))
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
                .width(16)
                .height(16)
                .style(move |_, _| svg::Style { color: Some(p.fg) }),
        )
        .center(BODY),
    )
    .padding(0)
    .on_press(message)
    .style(move |_, status| flat(&p, status))
    .into()
}

fn flat(p: &Palette, status: button::Status) -> button::Style {
    button::Style {
        background: (status != button::Status::Active).then(|| p.hover.into()),
        text_color: p.fg,
        border: border::rounded(0),
        ..button::Style::default()
    }
}
