use iced::widget::{Space, button, container, mouse_area, row, text};
use iced::{Alignment, Element, Length, border};

use crate::app::Message;
use crate::buffer::Buffer;
use crate::ui::theme::Palette;

pub const HEIGHT: f32 = 32.0;

pub fn view<'a>(tabs: &'a [Buffer], active: usize, closing: Option<usize>, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    let mut bar = row![].align_y(Alignment::Center).height(HEIGHT);
    for (i, buffer) in tabs.iter().enumerate() {
        let is_active = i == active;
        let marker = if buffer.dirty { "•" } else { "×" };
        let title = text(buffer.title())
            .size(13)
            .color(if is_active { p.fg } else { p.dim });
        // A tab being closed with unsaved changes asks right there, without a modal.
        let label = if closing == Some(i) {
            row![
                title,
                ask("Guardar", Message::CloseSave(i), &p),
                ask("Descartar", Message::CloseDiscard(i), &p),
                ask("Cancelar", Message::CloseCancel, &p),
            ]
        } else {
            row![
                title,
                button(text(marker).size(13).color(p.dim))
                    .padding([0, 4])
                    .on_press(Message::CloseTab(i))
                    .style(move |_, status| flat(&p, status)),
            ]
        }
        .spacing(8)
        .align_y(Alignment::Center);
        let tab = container(label)
            .padding([0, 12])
            .center_y(HEIGHT)
            .style(move |_| container::Style {
                // The 2px active border is drawn by the strip below the label.
                background: is_active.then_some(p.bg.into()),
                border: p.edge(),
                ..container::Style::default()
            });
        let tab = iced::widget::column![
            mouse_area(tab)
                .on_press(Message::SelectTab(i))
                .on_middle_press(Message::CloseTab(i)),
            container(Space::new().height(2.0))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(if is_active { p.accent } else { p.bg }.into()),
                    ..container::Style::default()
                }),
        ];
        bar = bar.push(tab.height(HEIGHT));
    }
    let new = button(text("+").size(15).color(p.dim))
        .padding([0, 12])
        .height(HEIGHT)
        .on_press(Message::NewTab)
        .style(move |_, status| flat(&p, status));
    let controls = row![
        control("–", Message::WindowMinimize, &p),
        control("□", Message::WindowMaximize, &p),
        control("×", Message::WindowClose, &p),
    ];
    container(
        row![
            bar,
            new,
            mouse_area(Space::new().width(Length::Fill).height(HEIGHT)).on_press(Message::WindowDrag),
            controls,
        ]
        .align_y(Alignment::Center),
    )
    .style(move |_| container::Style {
        background: Some(p.bg.into()),
        border: iced::Border {
            radius: border::Radius::from(0.0),
            ..p.edge()
        },
        ..container::Style::default()
    })
    .into()
}

fn ask<'a>(label: &'a str, message: Message, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    button(text(label).size(12).color(p.accent))
        .padding([0, 4])
        .on_press(message)
        .style(move |_, status| flat(&p, status))
        .into()
}

fn control<'a>(glyph: &'a str, message: Message, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    button(container(text(glyph).size(14).color(p.fg)).center(HEIGHT))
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
