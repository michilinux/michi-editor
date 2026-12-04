use iced::widget::text_editor;
use iced::widget::{column, container, mouse_area, scrollable, stack};
use iced::{Element, Length, Task, window};

use std::path::PathBuf;

use crate::buffer::{Buffer, SaveError, close_tab};
use crate::files;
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
    /// The tab whose unsaved changes are being asked about.
    closing: Option<usize>,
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
    CloseActive,
    CloseSave(usize),
    CloseDiscard(usize),
    CloseCancel,
    NextTab,
    NewTab,
    OpenDialog,
    PickedOpen(Vec<PathBuf>),
    Save,
    SaveAs,
    PickedSave(usize, Option<PathBuf>),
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
            closing: None,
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
            Message::CloseTab(i) if self.tabs[i].dirty => self.closing = Some(i),
            Message::CloseTab(i) => close_tab(&mut self.tabs, &mut self.active, i),
            Message::CloseActive => return self.update(Message::CloseTab(self.active)),
            Message::CloseDiscard(i) => {
                self.closing = None;
                close_tab(&mut self.tabs, &mut self.active, i);
            }
            Message::CloseSave(i) => return self.save(i),
            Message::CloseCancel => self.closing = None,
            Message::NextTab => self.active = (self.active + 1) % self.tabs.len(),
            Message::OpenDialog => return Task::perform(files::pick_open(), Message::PickedOpen),
            Message::PickedOpen(paths) => paths.into_iter().for_each(|p| self.open_path(p)),
            Message::Save => return self.save(self.active),
            Message::SaveAs => return self.save_as(self.active),
            Message::PickedSave(i, Some(path)) if i < self.tabs.len() => {
                self.tabs[i].syntax = Syntax::from_path(&path);
                self.tabs[i].path = Some(path);
                return self.save(i);
            }
            Message::PickedSave(..) => {}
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

    /// Opens `path` in a new tab, or in the starting empty tab if it was never touched.
    pub fn open_path(&mut self, path: PathBuf) {
        match std::fs::read(&path) {
            Ok(bytes) => {
                let buffer = Buffer::from_bytes(path, &bytes);
                let fresh = self.tabs.len() == 1 && self.tabs[0].path.is_none() && !self.tabs[0].dirty;
                if fresh && self.tabs[0].content.is_empty() {
                    self.tabs[0] = buffer;
                } else {
                    self.tabs.push(buffer);
                    self.active = self.tabs.len() - 1;
                }
                self.notice = None;
            }
            Err(e) => self.notice = Some(format!("No se pudo abrir {}: {e}", path.display())),
        }
    }

    /// Writes tab `i`; a tab with no path asks for one first. A tab that was being closed closes
    /// once it is saved, and stays open with the reason in the status bar if it is not.
    fn save(&mut self, i: usize) -> Task<Message> {
        let bytes = match self.tabs[i].to_bytes() {
            Ok(bytes) => bytes,
            Err(SaveError::ReadOnly) => {
                self.notice = Some("Archivo binario en solo lectura: no se puede guardar".into());
                return Task::none();
            }
            Err(SaveError::Unmappable(chars)) => {
                let list: String = chars.iter().take(8).collect();
                self.notice = Some(format!("{} no admite: {list}", self.tabs[i].encoding.name()));
                return Task::none();
            }
        };
        let Some(path) = self.tabs[i].path.clone() else {
            return self.save_as(i);
        };
        match files::write_atomic(&path, &bytes) {
            Ok(()) => {
                self.tabs[i].dirty = false;
                self.notice = None;
                if self.closing == Some(i) {
                    self.closing = None;
                    close_tab(&mut self.tabs, &mut self.active, i);
                }
            }
            Err(e) => self.notice = Some(format!("No se pudo guardar {}: {e}", path.display())),
        }
        Task::none()
    }

    fn save_as(&mut self, i: usize) -> Task<Message> {
        if self.tabs[i].read_only {
            self.notice = Some("Archivo binario en solo lectura: no se puede guardar".into());
            return Task::none();
        }
        Task::perform(files::pick_save(self.tabs[i].title()), move |path| {
            Message::PickedSave(i, path)
        })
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
                Command::Open => return self.update(Message::OpenDialog),
                Command::SaveAs => return self.save_as(self.active),
                Command::ReopenWithEncoding => return self.show_palette(Step::ReopenEncoding),
                Command::ChangeTheme => return self.show_palette(Step::Theme),
                Command::ChangeSyntax => return self.show_palette(Step::Syntax),
                Command::SaveWithEncoding => return self.show_palette(Step::SaveEncoding),
            },
            Step::Theme => {
                self.variant = if i == 0 { Variant::Dark } else { Variant::Light };
                self.palette = Palette::of(self.variant);
            }
            Step::Syntax => buffer.syntax = Syntax::ALL[i],
            Step::ReopenEncoding => {
                let reread = buffer
                    .path
                    .clone()
                    .filter(|_| !buffer.dirty)
                    .map(|p| (std::fs::read(&p), p));
                match reread {
                    Some((Ok(bytes), path)) => *buffer = Buffer::from_bytes_as(path, &bytes, palette::ENCODINGS[i]),
                    Some((Err(e), _)) => self.notice = Some(format!("No se pudo reabrir: {e}")),
                    None => self.notice = Some("Guarda o descarta los cambios antes de reabrir".into()),
                }
            }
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
                Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("o") => Some(Message::OpenDialog),
                Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("n") => Some(Message::NewTab),
                Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("w") => Some(Message::CloseActive),
                Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("s") => Some(if modifiers.shift() {
                    Message::SaveAs
                } else {
                    Message::Save
                }),
                Key::Named(Named::Tab) if modifiers.command() => Some(Message::NextTab),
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
            tabbar::view(&self.tabs, self.active, self.closing, &p),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("michi-editor-app-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn opening_a_file_reuses_the_untouched_start_tab() {
        let dir = scratch("open");
        fs::write(dir.join("a.toml"), "x = 1\n").unwrap();
        let (mut app, _) = App::new();
        app.open_path(dir.join("a.toml"));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].title(), "a.toml");
        app.open_path(dir.join("a.toml"));
        assert_eq!(app.tabs.len(), 2);
    }

    #[test]
    fn a_save_the_encoding_cannot_hold_writes_nothing_and_stays_dirty() {
        let dir = scratch("unmappable");
        fs::write(dir.join("a.txt"), "a€\n").unwrap();
        let (mut app, _) = App::new();
        app.open_path(dir.join("a.txt"));
        app.tabs[0].encoding = encoding_rs::ISO_8859_2;
        app.tabs[0].dirty = true;
        let _ = app.save(0);
        assert!(app.notice.as_deref().unwrap().contains('€'));
        assert!(app.tabs[0].dirty);
        assert_eq!(fs::read(dir.join("a.txt")).unwrap(), "a€\n".as_bytes());
    }

    #[test]
    fn a_failed_write_keeps_the_buffer_dirty_and_says_why() {
        let (mut app, _) = App::new();
        app.tabs[0].path = Some(scratch("gone").join("missing").join("a.txt"));
        app.tabs[0].dirty = true;
        let _ = app.save(0);
        assert!(app.tabs[0].dirty);
        assert!(app.notice.as_deref().unwrap().starts_with("No se pudo guardar"));
    }

    #[test]
    fn a_binary_file_cannot_be_saved() {
        let dir = scratch("binary");
        fs::write(dir.join("b.bin"), b"ab\0cd").unwrap();
        let (mut app, _) = App::new();
        app.open_path(dir.join("b.bin"));
        let _ = app.save(0);
        let _ = app.save_as(0);
        assert_eq!(fs::read(dir.join("b.bin")).unwrap(), b"ab\0cd");
        assert!(app.notice.as_deref().unwrap().contains("solo lectura"));
    }

    #[test]
    fn closing_a_dirty_tab_asks_and_discarding_leaves_one_empty_tab() {
        let (mut app, _) = App::new();
        app.tabs[0].dirty = true;
        let _ = app.update(Message::CloseTab(0));
        assert_eq!(app.closing, Some(0));
        assert!(app.tabs[0].dirty, "nothing closed yet");
        let _ = app.update(Message::CloseDiscard(0));
        assert_eq!((app.tabs.len(), app.closing), (1, None));
        assert!(!app.tabs[0].dirty);
    }

    #[test]
    fn saving_a_tab_that_was_being_closed_closes_it() {
        let dir = scratch("closing");
        fs::write(dir.join("a.txt"), "x\n").unwrap();
        let (mut app, _) = App::new();
        app.open_path(dir.join("a.txt"));
        app.open_path(dir.join("a.txt"));
        app.tabs[1].dirty = true;
        let _ = app.update(Message::CloseTab(1));
        let _ = app.update(Message::CloseSave(1));
        assert_eq!((app.tabs.len(), app.closing), (1, None));
    }
}
