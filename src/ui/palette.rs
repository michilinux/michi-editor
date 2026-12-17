use iced::widget::svg::{self, Svg};
use iced::widget::{Space, button, column, container, mouse_area, opaque, row, stack, text, text_input};
use iced::{Alignment, Element, Length, border};

use crate::app::Message;
use crate::i18n::{self, Key};
use crate::palette::{Command, Open, Step};
use crate::ui::theme::{Palette, icon};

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

/// The icon of entry `i`; only the command list has them.
fn command_icon(open: &Open, i: usize) -> Option<&'static [u8]> {
    use crate::palette::Command::*;
    if open.step != Step::Commands {
        return None;
    }
    Some(match Command::ALL[i] {
        Open => include_bytes!("../../assets/ui/open.svg").as_slice(),
        SaveAs => include_bytes!("../../assets/ui/save.svg"),
        Find => include_bytes!("../../assets/ui/search.svg"),
        Replace => include_bytes!("../../assets/ui/replace.svg"),
        ChangeTheme => include_bytes!("../../assets/ui/theme.svg"),
        ToggleWrap => include_bytes!("../../assets/ui/wrap.svg"),
        ChangeSyntax => include_bytes!("../../assets/ui/syntax.svg"),
        ReopenWithEncoding | SaveWithEncoding => include_bytes!("../../assets/ui/encoding.svg"),
        ChangeLanguage => include_bytes!("../../assets/ui/language.svg"),
        About => include_bytes!("../../assets/ui/about.svg"),
    })
}

pub fn input_id() -> iced::widget::Id {
    iced::widget::Id::new("palette-input")
}

/// The modal: a dimmed click-away backdrop and, near the top, a field over a filtered list.
pub fn view<'a>(open: &'a Open, p: &Palette) -> Element<'a, Message> {
    let p = *p;
    let labels = open.labels();
    let visible = open.visible();

    let mut list = column![].width(Length::Fill).padding([6, 6]).spacing(2);
    for (row, &i) in visible.iter().take(ROWS).enumerate() {
        let selected = row == open.selected;
        // The 3px orange bar on the left edge of the selected row.
        let bar = container(Space::new().width(3.0).height(16.0)).style(move |_| container::Style {
            background: selected.then(|| p.accent.into()),
            border: border::rounded(2),
            ..container::Style::default()
        });
        let keys = shortcut(open, i);
        let mut line = row![bar, Space::new().width(9.0)].align_y(Alignment::Center);
        if let Some(glyph) = command_icon(open, i) {
            line = line
                .push(icon(glyph, 14.0, if selected { p.fg } else { p.secondary }))
                .push(Space::new().width(8.0));
        }
        line = line
            .push(text(labels[i].clone()).size(14))
            .push(Space::new().width(Length::Fill));
        if !keys.is_empty() {
            line = line.push(
                container(text(keys).size(11).font(iced::Font::MONOSPACE).color(p.faint))
                    .padding([2, 6])
                    .style(move |_| container::Style {
                        background: Some(
                            if p.bg.r < 0.5 {
                                iced::Color::from_rgb8(0x38, 0x38, 0x38)
                            } else {
                                iced::Color::from_rgb8(0xD7, 0xD7, 0xD3)
                            }
                            .into(),
                        ),
                        border: border::rounded(4),
                        ..container::Style::default()
                    }),
            );
        }
        list = list.push(
            button(line)
                .width(Length::Fill)
                .padding(iced::Padding {
                    top: 7.0,
                    bottom: 7.0,
                    left: 0.0,
                    right: 10.0,
                })
                .on_press(Message::PaletteRun(i))
                .style(move |_, status| button::Style {
                    background: (selected || status != button::Status::Active).then(|| p.hover.into()),
                    text_color: p.fg,
                    border: border::rounded(6),
                    ..button::Style::default()
                }),
        );
    }
    if visible.is_empty() {
        list =
            list.push(container(text(i18n::text(open.lang, Key::NoResults)).size(14).color(p.faint)).padding([7, 12]));
    }

    let field = text_input(i18n::text(open.lang, Key::TypeCommand), &open.query)
        .id(input_id())
        .on_input(Message::PaletteQuery)
        .on_submit(Message::PaletteSubmit)
        .size(15)
        .padding([6, 0])
        .style(move |_, _| text_input::Style {
            background: iced::Color::TRANSPARENT.into(),
            border: iced::Border { width: 0.0, ..p.edge() },
            icon: p.faint,
            placeholder: p.faint,
            value: p.fg,
            selection: p.selection,
        });
    let search = Svg::new(svg::Handle::from_memory(
        include_bytes!("../../assets/ui/search.svg").as_slice(),
    ))
    .width(15)
    .height(15)
    .style(move |_, _| svg::Style { color: Some(p.faint) });
    let field = row![search, field]
        .spacing(10)
        .align_y(Alignment::Center)
        .padding([6, 14]);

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
        border: p.rounded(10.0),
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
        container(opaque(Palette::halo(panel)))
            .center_x(Length::Fill)
            .padding(iced::Padding {
                top: 48.0,
                ..Default::default()
            })
    ]
    .into()
}
