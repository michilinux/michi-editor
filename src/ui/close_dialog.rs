//! The question asked when a tab with unsaved changes is closed. It is a dialog over the editor, so
//! it does not depend on the room the tab has in the tab bar.

use iced::widget::{Space, button, column, container, mouse_area, opaque, row, stack, text};
use iced::{Element, Length, border};

use crate::app::Message;
use crate::i18n::{self, Key, Lang};
use crate::ui::theme::Palette;

const WIDTH: f32 = 440.0;

/// The dialog for tab `index`, named `name` in the question. Save and discard act on that tab, and
/// cancel, a click outside the dialog or Esc keep it open.
pub fn view<'a>(index: usize, name: &str, p: &Palette, lang: Lang) -> Element<'a, Message> {
    let p = *p;
    let question = text(i18n::unsaved_changes(lang, name)).size(15).color(p.fg);
    let buttons = row![
        Space::new().width(Length::Fill),
        choice(i18n::text(lang, Key::Cancel), Message::CloseCancel, false, &p),
        choice(i18n::text(lang, Key::Discard), Message::CloseDiscard(index), false, &p),
        choice(i18n::text(lang, Key::Save), Message::CloseSave(index), true, &p),
    ]
    .spacing(8);

    let panel = container(column![question, buttons].spacing(20))
        .width(WIDTH)
        .padding(20)
        .style(move |_| container::Style {
            background: Some(p.surface.into()),
            border: iced::Border {
                color: p.border,
                ..p.edge()
            },
            ..container::Style::default()
        });

    // A click outside the dialog is the same as cancelling.
    let scrim = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::CloseCancel);
    stack![opaque(scrim), container(opaque(panel)).center(Length::Fill),].into()
}

/// Dark text on the orange accent: the accent is the same orange as the text in the dark theme, so
/// the palette's own text colour would vanish on it.
const ON_ACCENT: iced::Color = iced::Color::BLACK;

/// A dialog button; the primary one is the accent colour.
fn choice<'a>(label: &'a str, message: Message, primary: bool, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    let text_color = if primary { ON_ACCENT } else { p.fg };
    button(text(label).size(14).color(text_color))
        .padding([6, 14])
        .on_press(message)
        .style(move |_, status| button::Style {
            background: Some(
                if primary {
                    p.accent
                } else if status == button::Status::Active {
                    p.surface
                } else {
                    p.hover
                }
                .into(),
            ),
            text_color,
            border: iced::Border {
                color: p.border,
                ..border::rounded(0)
            },
            ..button::Style::default()
        })
        .into()
}
