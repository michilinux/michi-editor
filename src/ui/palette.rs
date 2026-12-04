use iced::widget::{Space, button, column, container, mouse_area, opaque, stack, text, text_input};
use iced::{Element, Length, border};

use crate::app::Message;
use crate::palette::Open;
use crate::ui::theme::Palette;

const WIDTH: f32 = 480.0;
/// Enough for the longest list (the encodings), so nothing is hidden below the fold.
pub const ROWS: usize = 16;

pub fn input_id() -> iced::widget::Id {
    iced::widget::Id::new("palette-input")
}

/// The modal: a dimmed click-away backdrop and, near the top, a field over a filtered list.
pub fn view<'a>(open: &'a Open, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    let labels = open.labels();
    let visible = open.visible();

    let mut list = column![].width(Length::Fill);
    for (row, &i) in visible.iter().take(ROWS).enumerate() {
        let selected = row == open.selected;
        // The 2px orange marker is a layer over the row's left edge, as on the tabs.
        let marker = container(Space::new().width(2.0).height(Length::Fill)).style(move |_| container::Style {
            background: selected.then(|| p.accent.into()),
            ..container::Style::default()
        });
        let entry = button(text(labels[i].clone()).size(13))
            .width(Length::Fill)
            .padding([5, 12])
            .on_press(Message::PaletteRun(i))
            .style(move |_, status| button::Style {
                background: (selected || status != button::Status::Active).then(|| p.hover.into()),
                text_color: if selected { p.accent_text } else { p.fg },
                border: border::rounded(0),
                ..button::Style::default()
            });
        list = list.push(stack![entry, marker]);
    }
    if visible.is_empty() {
        list = list.push(container(text("Sin resultados").size(13).color(p.dim)).padding([5, 12]));
    }

    let field = text_input("Escribe una acción…", &open.query)
        .id(input_id())
        .on_input(Message::PaletteQuery)
        .on_submit(Message::PaletteSubmit)
        .size(14)
        .padding([8, 12])
        .style(move |_, _| text_input::Style {
            // Transparent, so the panel's own border stays visible around the field.
            background: iced::Color::TRANSPARENT.into(),
            border: iced::Border { width: 0.0, ..p.edge() },
            icon: p.dim,
            placeholder: p.dim,
            value: p.fg,
            selection: p.selection,
        });

    let panel = container(column![
        field,
        container(Space::new().height(1.0)).width(Length::Fill).style(move |_| {
            container::Style {
                background: Some(p.border.into()),
                ..container::Style::default()
            }
        }),
        list
    ])
    .width(WIDTH)
    .style(move |_| container::Style {
        background: Some(p.surface.into()),
        border: iced::Border {
            color: p.accent,
            ..p.edge()
        },
        ..container::Style::default()
    });

    // A scrim over the editor, so the modal stands apart from the text behind it.
    let scrim = container(Space::new().width(Length::Fill).height(Length::Fill)).style(|_| container::Style {
        background: Some(iced::Color::from_rgba8(0, 0, 0, 0.45).into()),
        ..container::Style::default()
    });
    let backdrop = mouse_area(scrim).on_press(Message::PaletteClose);
    stack![
        opaque(backdrop),
        container(opaque(panel)).center_x(Length::Fill).padding(iced::Padding {
            top: 48.0,
            ..Default::default()
        })
    ]
    .into()
}
