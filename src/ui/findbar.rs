use iced::widget::{Space, button, container, row, text, text_input};
use iced::{Alignment, Element, Length, border};

use crate::app::Message;
use crate::i18n::{self, Key, Lang};
use crate::ui::theme::Palette;

pub struct State {
    pub query: String,
    pub with: String,
    pub replace: bool,
}

pub fn find_id() -> iced::widget::Id {
    iced::widget::Id::new("find-input")
}

/// The bar above the status bar: a search field, and a replace field when `replace` is on.
pub fn view<'a>(state: &'a State, count: usize, p: &Palette, lang: Lang) -> Element<'a, Message> {
    let p = *p;
    let field = |placeholder: &'static str, value: &'a str, on_input: fn(String) -> Message| {
        text_input(placeholder, value)
            .on_input(on_input)
            .size(13)
            .padding([3, 8])
            .width(220)
            .style(move |_, _| text_input::Style {
                background: p.bg.into(),
                border: p.edge(),
                icon: p.dim,
                placeholder: p.dim,
                value: p.fg,
                selection: p.selection,
            })
    };
    let mut bar = row![
        field(i18n::text(lang, Key::Find), &state.query, Message::FindQuery)
            .id(find_id())
            .on_submit(Message::FindNext),
        action("‹", Message::FindPrev, &p),
        action("›", Message::FindNext, &p),
        text(format!("{count}")).size(12).color(p.dim),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if state.replace {
        bar = bar
            .push(
                field(i18n::text(lang, Key::Replace), &state.with, Message::ReplaceText).on_submit(Message::ReplaceOne),
            )
            .push(action(i18n::text(lang, Key::Replace), Message::ReplaceOne, &p))
            .push(action(i18n::text(lang, Key::All), Message::ReplaceAll, &p));
    }
    bar = bar
        .push(Space::new().width(Length::Fill))
        .push(action("×", Message::FindClose, &p));
    container(bar.padding([4, 12]))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(p.surface.into()),
            border: p.edge(),
            ..container::Style::default()
        })
        .into()
}

fn action<'a>(label: &'a str, message: Message, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    button(text(label).size(12))
        .padding([2, 8])
        .on_press(message)
        .style(move |_, status| button::Style {
            background: Some(p.hover.into()),
            text_color: if status == button::Status::Active {
                p.fg
            } else {
                p.accent_text
            },
            border: border::rounded(0),
            ..button::Style::default()
        })
        .into()
}
