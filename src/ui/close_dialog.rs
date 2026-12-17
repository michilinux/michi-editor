//! The question asked when a tab with unsaved changes is closed. It is a dialog over the editor, so
//! it does not depend on the room the tab has in the tab bar.

use iced::font::Weight;
use iced::widget::svg::{self, Svg};
use iced::widget::{Space, button, column, container, mouse_area, opaque, row, stack, text};
use iced::{Element, Length};

use crate::app::{Message, ui_font};
use crate::i18n::{self, Key, Lang};
use crate::ui::theme::Palette;

const WIDTH: f32 = 440.0;

/// The dialog for tab `index`, named `name` in the question. Save and discard act on that tab, and
/// cancel, a click outside the dialog or Esc keep it open.
pub fn view<'a>(index: usize, name: &str, p: &Palette, lang: Lang) -> Element<'a, Message> {
    let p = *p;
    let icon = Svg::new(svg::Handle::from_memory(
        include_bytes!("../../assets/ui/document-warning.svg").as_slice(),
    ))
    .width(22)
    .height(22)
    .style(move |_, _| svg::Style {
        color: Some(p.accent_text),
    });
    let question = text(i18n::unsaved_changes(lang, name))
        .size(15)
        .font(iced::Font {
            weight: Weight::Semibold,
            ..ui_font()
        })
        .color(p.fg);
    let hint = text(i18n::text(lang, Key::UnsavedHint)).size(13).color(p.secondary);
    let buttons = row![
        Space::new().width(Length::Fill),
        choice(i18n::text(lang, Key::Cancel), Message::CloseCancel, Kind::Ghost, &p),
        choice(
            i18n::text(lang, Key::Discard),
            Message::CloseDiscard(index),
            Kind::Destructive,
            &p
        ),
        choice(
            i18n::text(lang, Key::Save),
            Message::CloseSave(index),
            Kind::Primary,
            &p
        ),
    ]
    .spacing(8);

    let panel = container(column![icon, column![question, hint].spacing(4), buttons].spacing(14))
        .width(WIDTH)
        .padding(20)
        .style(move |_| container::Style {
            background: Some(p.surface.into()),
            border: p.rounded(10.0),
            ..container::Style::default()
        });

    // A click outside the dialog is the same as cancelling.
    let scrim = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::CloseCancel);
    stack![
        opaque(scrim),
        container(opaque(Palette::halo(panel))).center(Length::Fill),
    ]
    .into()
}

/// The palette's dark text, on the orange fill in both themes.
const ON_ACCENT: iced::Color = iced::Color::from_rgb(0x24 as f32 / 255.0, 0x24 as f32 / 255.0, 0x24 as f32 / 255.0);

#[derive(Clone, Copy)]
enum Kind {
    Ghost,
    Destructive,
    Primary,
}

/// A dialog button: ghost, soft destructive (the error colour, tinted) or the orange primary.
fn choice<'a>(label: &'a str, message: Message, kind: Kind, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    let text_color = match kind {
        Kind::Ghost => p.secondary,
        Kind::Destructive => p.error,
        Kind::Primary => ON_ACCENT,
    };
    let font = iced::Font {
        weight: if matches!(kind, Kind::Primary) {
            Weight::Semibold
        } else {
            Weight::Normal
        },
        ..ui_font()
    };
    button(text(label).size(14).font(font).color(text_color))
        .padding([6, 14])
        .on_press(message)
        .style(move |_, status| {
            let hovered = status != button::Status::Active;
            let tint = |a: f32| iced::Color { a, ..p.error };
            let (background, border_color) = match kind {
                Kind::Ghost => (hovered.then_some(p.hover), iced::Color::TRANSPARENT),
                Kind::Destructive => (Some(tint(if hovered { 0.2 } else { 0.14 })), tint(0.35)),
                Kind::Primary => (Some(p.accent), iced::Color::TRANSPARENT),
            };
            button::Style {
                background: background.map(Into::into),
                text_color,
                border: iced::Border {
                    color: border_color,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
}
