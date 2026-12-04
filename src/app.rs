use iced::widget::text_editor;
use iced::widget::{column, container, mouse_area, scrollable, stack};
use iced::{Element, Length, Task, window};

use crate::buffer::{Buffer, close_tab};
use crate::ui::editor::{self, Settings};
use crate::ui::theme::{Palette, Variant};
use crate::ui::{statusbar, tabbar};

pub struct App {
    tabs: Vec<Buffer>,
    active: usize,
    palette: Palette,
    settings: Settings,
    /// Scroll offset and size of the editor's viewport, as last reported.
    viewport: (f32, f32, f32),
    /// A message for the status bar, such as a failed save.
    notice: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Edit(text_editor::Action),
    Scrolled { y: f32, width: f32, height: f32 },
    ToggleGutter,
    ToggleWrap,
    OpenPalette,
    PickSyntax,
    PickEncoding,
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
            settings: Settings {
                gutter: false,
                wrap: false,
            },
            viewport: (0.0, 0.0, 0.0),
            notice: None,
        };
        (app, Task::none())
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Edit(action) => {
                // The scrollable owns scrolling unless the editor wraps and scrolls itself.
                if let text_editor::Action::Scroll { lines } = action
                    && !self.settings.wrap
                {
                    let dy = lines as f32 * editor::LINE_HEIGHT;
                    return iced::widget::operation::scroll_by(
                        editor::scroll_id(),
                        scrollable::AbsoluteOffset { x: 0.0, y: dy },
                    );
                }
                let buffer = &mut self.tabs[self.active];
                if !(action.is_edit() && buffer.read_only) {
                    buffer.dirty |= action.is_edit();
                    buffer.content.perform(action);
                }
                if !self.settings.wrap {
                    return self.follow_cursor();
                }
            }
            Message::Scrolled { y, width, height } => self.viewport = (y, width, height),
            Message::ToggleGutter => self.settings.gutter = !self.settings.gutter,
            Message::ToggleWrap => self.settings.wrap = !self.settings.wrap,
            // The palette arrives in its own task; these only open it there.
            Message::OpenPalette | Message::PickSyntax | Message::PickEncoding => {}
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

    fn follow_cursor(&self) -> Task<Message> {
        let line = self.tabs[self.active].content.cursor().position.line;
        match editor::follow_target(line, self.viewport.0, self.viewport.2) {
            Some(y) => iced::widget::operation::scroll_to(
                editor::scroll_id(),
                scrollable::AbsoluteOffset { x: None, y: Some(y) },
            ),
            None => Task::none(),
        }
    }

    pub fn subscription(&self) -> iced::Subscription<Message> {
        iced::keyboard::listen().filter_map(|event| match event {
            iced::keyboard::Event::KeyPressed { key, modifiers, .. }
                if modifiers.command() && key.as_ref() == iced::keyboard::Key::Character("l") =>
            {
                Some(Message::ToggleGutter)
            }
            _ => None,
        })
    }

    pub fn view(&self) -> Element<'_, Message> {
        let p = self.palette;
        let editor = editor::view(&self.tabs[self.active], self.settings, self.viewport.1, &p);
        let page = column![
            tabbar::view(&self.tabs, self.active, &p),
            editor,
            statusbar::view(&self.tabs[self.active], self.notice.as_deref(), &p)
        ];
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
