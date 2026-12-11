use iced::widget::{Space, button, column, container, mouse_area, opaque, row, stack, text, text_input};
use iced::{Element, Length, border};

use crate::app::Message;
use crate::i18n::{self, Key};
use crate::palette::{Open, Step};
use crate::ui::theme::Palette;

const WIDTH: f32 = 480.0;
/// Enough for the longest list (the encodings), so nothing is hidden below the fold.
pub const ROWS: usize = 16;

/// The key combination shown at the right of entry `i`; only the command list has any.
fn shortcut(open: &Open, i: usize) -> &'static str {
    match open.step {
        Step::Commands => crate::palette::Command::ALL[i].shortcut().unwrap_or(""),
        _ => "",
    }
}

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
        list = list.push(
            button(row![
                text(labels[i].clone()).size(14),
                Space::new().width(Length::Fill),
                text(shortcut(open, i)).size(12).color(p.dim),
            ])
            .width(Length::Fill)
            .padding([5, 12])
            .on_press(Message::PaletteRun(i))
            .style(move |_, status| button::Style {
                background: if selected {
                    Some(p.accent_tint.into())
                } else {
                    (status != button::Status::Active).then(|| p.hover.into())
                },
                text_color: p.fg,
                border: border::rounded(0),
                ..button::Style::default()
            }),
        );
    }
    if visible.is_empty() {
        list = list.push(container(text(i18n::text(open.lang, Key::NoResults)).size(14).color(p.dim)).padding([5, 12]));
    }

    let field = text_input(i18n::text(open.lang, Key::TypeCommand), &open.query)
        .id(input_id())
        .on_input(Message::PaletteQuery)
        .on_submit(Message::PaletteSubmit)
        .size(15)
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
    // The border is 1px, so the rows inside must not be allowed to paint over it.
    .padding(1)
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
