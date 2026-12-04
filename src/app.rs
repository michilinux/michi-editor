use iced::widget::{column, container, mouse_area, stack, text_editor};
use iced::{Element, Length, Task, window};

use crate::buffer::{Buffer, close_tab};
use crate::ui::tabbar;
use crate::ui::theme::{Palette, Variant};

pub struct App {
    tabs: Vec<Buffer>,
    active: usize,
    palette: Palette,
}

#[derive(Debug, Clone)]
pub enum Message {
    Edit(text_editor::Action),
    SelectTab(usize),
    CloseTab(usize),
    NewTab,
    WindowMinimize,
    WindowMaximize,
    WindowClose,
    WindowDrag,
    WindowResize(window::Direction),
}

impl App {
    pub fn new() -> (App, Task<Message>) {
        let app = App {
            tabs: vec![Buffer::empty()],
            active: 0,
            palette: Palette::of(Variant::Dark),
        };
        (app, Task::none())
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Edit(action) => {
                let buffer = &mut self.tabs[self.active];
                if !(action.is_edit() && buffer.read_only) {
                    buffer.dirty |= action.is_edit();
                    buffer.content.perform(action);
                }
            }
            Message::SelectTab(i) => self.active = i,
            Message::CloseTab(i) => close_tab(&mut self.tabs, &mut self.active, i),
            Message::NewTab => {
                self.tabs.push(Buffer::empty());
                self.active = self.tabs.len() - 1;
            }
            Message::WindowMinimize => return window::oldest().and_then(|id| window::minimize(id, true)),
            Message::WindowMaximize => return window::oldest().and_then(window::toggle_maximize),
            Message::WindowClose => return window::oldest().and_then(window::close),
            Message::WindowDrag => return window::oldest().and_then(window::drag),
            Message::WindowResize(direction) => {
                return window::oldest().and_then(move |id| window::drag_resize(id, direction));
            }
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let p = self.palette;
        let editor = text_editor(&self.tabs[self.active].content)
            .height(Length::Fill)
            .padding(12)
            .on_action(Message::Edit)
            .style(move |_, _| text_editor::Style {
                background: p.bg.into(),
                border: iced::Border { width: 0.0, ..p.edge() },
                placeholder: p.dim,
                value: p.fg,
                selection: p.selection,
            });
        let page = column![tabbar::view(&self.tabs, self.active, &p), editor];
        stack![page, resize_handles()].into()
    }
}

/// Thin strips along the window edges that start a resize, since the window has no decorations.
fn resize_handles<'a>() -> Element<'a, Message> {
    use window::Direction::*;
    let edge = 4.0;
    let strip = |d, w: Length, h: Length| {
        mouse_area(container(iced::widget::Space::new()).width(w).height(h))
            .on_press(Message::WindowResize(d))
            .interaction(match d {
                North | South => iced::mouse::Interaction::ResizingVertically,
                East | West => iced::mouse::Interaction::ResizingHorizontally,
                _ => iced::mouse::Interaction::Crosshair,
            })
    };
    let fill = Length::Fill;
    let e = Length::Fixed(edge);
    let top = iced::widget::row![strip(NorthWest, e, e), strip(North, fill, e), strip(NorthEast, e, e)];
    let bottom = iced::widget::row![strip(SouthWest, e, e), strip(South, fill, e), strip(SouthEast, e, e)];
    let middle = iced::widget::row![
        strip(West, e, fill),
        iced::widget::Space::new().width(fill),
        strip(East, e, fill)
    ];
    column![top, middle.height(fill), bottom].into()
}
