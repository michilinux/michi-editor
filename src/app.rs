use iced::widget::text_editor;
use iced::widget::{column, container, mouse_area, scrollable, stack};
use iced::{Element, Length, Task, window};

use crate::buffer::{Buffer, close_tab};
use crate::palette::{self, Command, Step};
use crate::syntax::Syntax;
use crate::ui::editor::{self, Settings};
use crate::ui::theme::{Palette, Variant};
use crate::ui::{palette as palette_ui, statusbar, tabbar};

pub struct App {
    tabs: Vec<Buffer>,
    active: usize,
    palette: Palette,
    variant: Variant,
    open_palette: Option<palette::Open>,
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
    PaletteQuery(String),
    PaletteSubmit,
    PaletteMove(i32),
    PaletteRun(usize),
    PaletteClose,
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
            variant: Variant::Dark,
            open_palette: None,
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
            Message::OpenPalette => return self.show_palette(Step::Commands),
            Message::PickSyntax => return self.show_palette(Step::Syntax),
            Message::PickEncoding => return self.show_palette(Step::SaveEncoding),
            Message::PaletteQuery(query) => {
                if let Some(open) = &mut self.open_palette {
                    open.query = query;
                    open.selected = 0;
                }
            }
            Message::PaletteMove(delta) => {
                if let Some(open) = &mut self.open_palette {
                    let shown = open.visible().len().min(8);
                    open.selected = (open.selected as i32 + delta).clamp(0, shown.max(1) as i32 - 1) as usize;
                }
            }
            Message::PaletteSubmit => {
                let chosen = self
                    .open_palette
                    .as_ref()
                    .and_then(|o| o.visible().get(o.selected).copied());
                if let Some(i) = chosen {
                    return self.run_palette(i);
                }
            }
            Message::PaletteRun(i) => return self.run_palette(i),
            Message::PaletteClose => self.open_palette = None,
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

    fn show_palette(&mut self, step: Step) -> Task<Message> {
        self.open_palette = Some(palette::Open::new(step));
        iced::widget::operation::focus(palette_ui::input_id())
    }

    /// Runs entry `i` of the palette's current list: a command, or the choice in a second step.
    fn run_palette(&mut self, i: usize) -> Task<Message> {
        let Some(open) = self.open_palette.take() else {
            return Task::none();
        };
        let buffer = &mut self.tabs[self.active];
        match open.step {
            Step::Commands => match Command::ALL[i] {
                Command::ToggleWrap => self.settings.wrap = !self.settings.wrap,
                Command::ChangeTheme => return self.show_palette(Step::Theme),
                Command::ChangeSyntax => return self.show_palette(Step::Syntax),
                Command::SaveWithEncoding => return self.show_palette(Step::SaveEncoding),
            },
            Step::Theme => {
                self.variant = if i == 0 { Variant::Dark } else { Variant::Light };
                self.palette = Palette::of(self.variant);
            }
            Step::Syntax => buffer.syntax = Syntax::ALL[i],
            Step::SaveEncoding => {
                let enc = palette::ENCODINGS[i];
                // A UTF-16 file without a BOM cannot be told from binary, so it gets one.
                buffer.bom = enc == encoding_rs::UTF_16LE || enc == encoding_rs::UTF_16BE;
                buffer.encoding = enc;
                buffer.dirty = true;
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
        use iced::keyboard::{Event, Key, key::Named};
        iced::keyboard::listen().filter_map(|event| match event {
            Event::KeyPressed { key, modifiers, .. } => match key.as_ref() {
                Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("l") => Some(Message::ToggleGutter),
                Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("p") => Some(Message::OpenPalette),
                Key::Named(Named::Escape) => Some(Message::PaletteClose),
                Key::Named(Named::ArrowUp) => Some(Message::PaletteMove(-1)),
                Key::Named(Named::ArrowDown) => Some(Message::PaletteMove(1)),
                _ => None,
            },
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
        let mut layers = stack![page, resize_handles()];
        if let Some(open) = &self.open_palette {
            layers = layers.push(palette_ui::view(open, &p));
        }
        layers.into()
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
