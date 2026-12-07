use iced::widget::text_editor;
use iced::widget::{column, container, mouse_area, scrollable, stack};
use iced::{Element, Length, Task, window};

use std::path::PathBuf;

use crate::buffer::{Buffer, EditKind, SaveError, close_tab};
use crate::config::{self, Config};
use crate::files;
use crate::find;
use crate::palette::{self, Command, Step};
use crate::syntax::Syntax;
use crate::ui::editor::{self, Settings};
use crate::ui::findbar;
use crate::ui::theme::{Palette, Variant};
use crate::ui::{about, palette as palette_ui, statusbar, tabbar};

pub struct App {
    tabs: Vec<Buffer>,
    active: usize,
    palette: Palette,
    variant: Variant,
    open_palette: Option<palette::Open>,
    about: bool,
    maximized: bool,
    /// The tab whose unsaved changes are being asked about.
    closing: Option<usize>,
    find: Option<findbar::State>,
    config: Config,
    /// Where the config is saved; `None` keeps it in memory, as the tests do.
    config_path: Option<PathBuf>,
    settings: Settings,
    /// Scroll offsets (x, y) and size of the editor's viewport, as last reported.
    viewport: (f32, f32, f32, f32),
    /// A message for the status bar, such as a failed save.
    notice: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Edit(text_editor::Action),
    Scrolled {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    },
    ToggleGutter,
    Undo,
    Redo,
    /// A palette command, run from its key combination.
    Run(Command),
    OpenPalette,
    PickSyntax,
    PickEncoding,
    PaletteQuery(String),
    PaletteSubmit,
    PaletteMove(i32),
    PaletteRun(usize),
    PaletteClose,
    AboutClose,
    /// The window changed size: ask whether it is maximized now.
    Resized,
    Maximized(bool),
    FindOpen(bool),
    FindQuery(String),
    FindNext,
    FindPrev,
    ReplaceText(String),
    ReplaceOne,
    ReplaceAll,
    FindClose,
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
        App::with_config(config::load(), config::path())
    }

    pub fn with_config(config: Config, config_path: Option<PathBuf>) -> (App, Task<Message>) {
        // Leaked once at startup: iced wants a 'static family name.
        let font = config
            .font
            .as_deref()
            .map_or(iced::Font::with_name("Noto Sans Mono"), |name| {
                iced::Font::with_name(Box::leak(name.to_string().into_boxed_str()))
            });
        let app = App {
            tabs: vec![Buffer::empty()],
            active: 0,
            palette: Palette::of(config.theme),
            variant: config.theme,
            open_palette: None,
            about: false,
            maximized: false,
            closing: None,
            find: None,
            config,
            config_path,
            settings: Settings {
                gutter: false,
                wrap: false,
                font,
            },
            viewport: (0.0, 0.0, 0.0, 0.0),
            notice: None,
        };
        (app, Task::none())
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Edit(action) => {
                // The scrollable owns scrolling unless the editor wraps and scrolls itself.
                if let text_editor::Action::Scroll { lines } = action {
                    let dy = lines as f32 * editor::LINE_HEIGHT;
                    return iced::widget::operation::scroll_by(
                        editor::scroll_id(),
                        scrollable::AbsoluteOffset { x: 0.0, y: dy },
                    );
                }
                let buffer = &mut self.tabs[self.active];
                if !(action.is_edit() && buffer.read_only) {
                    if let text_editor::Action::Edit(edit) = &action {
                        buffer.before_edit(match edit {
                            text_editor::Edit::Insert(_) => Some(EditKind::Typing),
                            text_editor::Edit::Backspace => Some(EditKind::Backspace),
                            text_editor::Edit::Delete => Some(EditKind::Delete),
                            _ => None,
                        });
                    } else {
                        buffer.moved();
                    }
                    buffer.dirty |= action.is_edit();
                    buffer.content.perform(action);
                }
                return self.follow_cursor();
            }
            Message::Scrolled { x, y, width, height } => self.viewport = (x, y, width, height),
            Message::Undo | Message::Redo if self.tabs[self.active].read_only => {}
            Message::Undo => {
                self.tabs[self.active].undo();
                return self.follow_cursor();
            }
            Message::Redo => {
                self.tabs[self.active].redo();
                return self.follow_cursor();
            }
            Message::Run(command) => return self.run_command(command),
            Message::ToggleGutter => self.settings.gutter = !self.settings.gutter,
            Message::OpenPalette => return self.show_palette(Step::Commands),
            Message::PickSyntax => return self.show_palette(Step::Syntax),
            Message::PickEncoding => return self.show_palette(Step::EncodingChoice),
            Message::PaletteQuery(query) => {
                if let Some(open) = &mut self.open_palette {
                    open.query = query;
                    open.selected = 0;
                }
            }
            Message::PaletteMove(delta) => {
                if let Some(open) = &mut self.open_palette {
                    let shown = open.visible().len().min(palette_ui::ROWS);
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
            // Esc closes the palette if it is open, and otherwise the find bar.
            Message::AboutClose => self.about = false,
            Message::Resized => return window::oldest().and_then(window::is_maximized).map(Message::Maximized),
            Message::Maximized(m) => self.maximized = m,
            Message::PaletteClose => {
                if self.about {
                    self.about = false;
                } else if self.open_palette.take().is_none() {
                    self.find = None;
                }
            }
            Message::FindOpen(replace) => {
                let query = self.find.take().map(|f| f.query).unwrap_or_default();
                self.find = Some(findbar::State {
                    query,
                    with: String::new(),
                    replace,
                });
                return iced::widget::operation::focus(findbar::find_id());
            }
            Message::FindQuery(query) => {
                if let Some(f) = &mut self.find {
                    f.query = query;
                }
                return self.select_match(false, true);
            }
            Message::ReplaceText(with) => {
                if let Some(f) = &mut self.find {
                    f.with = with;
                }
            }
            Message::FindNext => return self.select_match(false, false),
            Message::FindPrev => return self.select_match(true, false),
            Message::ReplaceOne => return self.replace_one(),
            Message::ReplaceAll => self.replace_all(),
            Message::FindClose => self.find = None,
            Message::SelectTab(i) => self.active = i,
            Message::CloseTab(i) if self.tabs[i].dirty => self.closing = Some(i),
            Message::CloseTab(i) => self.remove_tab(i),
            Message::CloseActive => return self.update(Message::CloseTab(self.active)),
            Message::CloseDiscard(i) => {
                self.remove_tab(i);
            }
            Message::CloseSave(i) => return self.save(i),
            Message::CloseCancel => self.closing = None,
            Message::NextTab => self.active = (self.active + 1) % self.tabs.len(),
            Message::OpenDialog => return Task::perform(files::pick_open(), Message::PickedOpen),
            Message::PickedOpen(paths) => self.open_all(paths),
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
            // Unsaved work is asked about, tab by tab, before the window goes.
            Message::WindowClose => match self.tabs.iter().position(|t| t.dirty) {
                Some(i) => {
                    self.active = i;
                    self.closing = Some(i);
                }
                None => return window::oldest().and_then(window::close),
            },
            Message::WindowDrag => return window::oldest().and_then(window::drag),
            Message::WindowResize(direction) => {
                return window::oldest().and_then(move |id| window::drag_resize(id, direction));
            }
        }
        Task::none()
    }

    /// Closes tab `i`, keeping the close prompt on the tab it was asked about.
    fn remove_tab(&mut self, i: usize) {
        close_tab(&mut self.tabs, &mut self.active, i);
        self.closing = match self.closing {
            Some(c) if c == i => None,
            Some(c) if c > i => Some(c - 1),
            other => other,
        };
    }

    /// Opens every path, keeping going past one that fails and reporting all the failures.
    pub fn open_all(&mut self, paths: Vec<PathBuf>) {
        let mut errors = Vec::new();
        for path in paths {
            self.open_path(path);
            errors.extend(self.notice.take());
        }
        self.notice = (!errors.is_empty()).then(|| errors.join("; "));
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
                    self.remove_tab(i);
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

    /// Selects the next (or previous) match of the find bar's text, moving the view to it. While
    /// typing (`keep_place`) a match under the cursor stays put instead of jumping on.
    fn select_match(&mut self, backwards: bool, keep_place: bool) -> Task<Message> {
        let Some(find) = &self.find else { return Task::none() };
        let content = &mut self.tabs[self.active].content;
        let text = content.text();
        let cursor = content.cursor();
        let at = |p: iced::widget::text_editor::Position| find::offset(&text, p.line, p.column);
        let (caret, anchor) = (at(cursor.position), cursor.selection.map_or(at(cursor.position), at));
        let from = match (backwards, keep_place) {
            (true, _) => caret.min(anchor),
            (false, true) => caret.min(anchor),
            (false, false) => caret.max(anchor),
        };
        let Some(range) = find::next(&text, &find.query, from, backwards) else {
            return Task::none();
        };
        let pos = |off| {
            let (line, column) = find::position(&text, off);
            iced::widget::text_editor::Position { line, column }
        };
        self.tabs[self.active].moved();
        let content = &mut self.tabs[self.active].content;
        content.move_to(iced::widget::text_editor::Cursor {
            position: pos(range.end),
            selection: Some(pos(range.start)),
        });
        self.follow_cursor()
    }

    /// Replaces the selected match and moves to the next one; with no match selected it only moves.
    fn replace_one(&mut self) -> Task<Message> {
        let Some(find) = &self.find else { return Task::none() };
        let buffer = &mut self.tabs[self.active];
        let selected = buffer.content.selection().unwrap_or_default();
        if !buffer.read_only
            && !find.query.is_empty()
            && find::matches(&selected, &find.query)
                .first()
                .is_some_and(|r| r.len() == selected.len())
        {
            let with = find.with.clone();
            buffer.checkpoint();
            buffer.content.perform(iced::widget::text_editor::Action::Edit(
                iced::widget::text_editor::Edit::Paste(std::sync::Arc::new(with)),
            ));
            buffer.dirty = true;
        }
        self.select_match(false, false)
    }

    fn replace_all(&mut self) {
        let Some(find) = &self.find else { return };
        let buffer = &mut self.tabs[self.active];
        if buffer.read_only {
            return;
        }
        let (text, count) = find::replace_all(&buffer.content.text(), &find.query, &find.with);
        if count > 0 {
            buffer.checkpoint();
            buffer.content = iced::widget::text_editor::Content::with_text(&text);
            buffer.dirty = true;
        }
        self.notice = Some(format!("{count} reemplazos"));
    }

    fn show_palette(&mut self, step: Step) -> Task<Message> {
        self.open_palette = Some(palette::Open::new(step));
        iced::widget::operation::focus(palette_ui::input_id())
    }

    fn run_command(&mut self, command: Command) -> Task<Message> {
        self.open_palette = None;
        match command {
            Command::ToggleWrap => self.settings.wrap = !self.settings.wrap,
            Command::Open => return self.update(Message::OpenDialog),
            Command::SaveAs => return self.save_as(self.active),
            Command::Find => return self.update(Message::FindOpen(false)),
            Command::Replace => return self.update(Message::FindOpen(true)),
            Command::ReopenWithEncoding => return self.show_palette(Step::ReopenEncoding),
            Command::ChangeTheme => return self.show_palette(Step::Theme),
            Command::ChangeSyntax => return self.show_palette(Step::Syntax),
            Command::SaveWithEncoding => return self.show_palette(Step::SaveEncoding),
            Command::About => self.about = true,
        }
        Task::none()
    }

    /// Runs entry `i` of the palette's current list: a command, or the choice in a second step.
    fn run_palette(&mut self, i: usize) -> Task<Message> {
        let Some(open) = self.open_palette.take() else {
            return Task::none();
        };
        let buffer = &mut self.tabs[self.active];
        match open.step {
            Step::Commands => return self.run_command(Command::ALL[i]),
            Step::Theme => {
                self.variant = if i == 0 { Variant::Dark } else { Variant::Light };
                self.palette = Palette::of(self.variant);
                self.config.theme = self.variant;
                if let Some(path) = &self.config_path
                    && let Err(e) = config::save(path, &self.config)
                {
                    self.notice = Some(format!("No se pudo guardar la configuración: {e}"));
                }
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
            Step::EncodingChoice => {
                return self.show_palette(if i == 0 {
                    Step::ReopenEncoding
                } else {
                    Step::SaveEncoding
                });
            }
            Step::SaveEncoding if buffer.read_only => {}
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

    /// Scrolls so the cursor is on screen, in both directions.
    fn follow_cursor(&self) -> Task<Message> {
        let content = &self.tabs[self.active].content;
        let at = content.cursor().position;
        let (x, y, width, height) = self.viewport;
        let row = if self.settings.wrap && width > 0.0 {
            let gutter = if self.settings.gutter {
                editor::gutter_width(content.line_count())
            } else {
                0.0
            };
            let cols = ((width - 2.0 * editor::PAD - gutter) / editor::CHAR_WIDTH) as usize;
            let lines: Vec<String> = content.lines().map(|l| l.text.to_string()).collect();
            editor::visual_row(lines.iter().map(String::as_str), at.line, at.column, cols)
        } else {
            at.line
        };
        let y = editor::follow_target(row, y, height);
        // The column is a byte offset into the line.
        let before = content
            .line(at.line)
            .and_then(|l| l.text.get(..at.column).map(editor::display_cols))
            .unwrap_or(0);
        let gutter = if self.settings.gutter {
            editor::gutter_width(content.line_count())
        } else {
            0.0
        };
        let x = editor::follow_x(editor::PAD + gutter + before as f32 * editor::CHAR_WIDTH, x, width);
        if x.is_none() && y.is_none() {
            return Task::none();
        }
        iced::widget::operation::scroll_to(editor::scroll_id(), scrollable::AbsoluteOffset { x, y })
    }

    pub fn subscription(&self) -> iced::Subscription<Message> {
        use iced::event::{self, Event, Status};
        use iced::keyboard;
        // A focused text field handles Esc itself, so this listens to captured events too and
        // `shortcut` decides which of them still count.
        let keys = event::listen_with(|event, status, _| match event {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                shortcut(&key, modifiers, status == Status::Captured)
            }
            _ => None,
        });
        let close = iced::window::close_requests().map(|_| Message::WindowClose);
        let resized = iced::window::resize_events().map(|_| Message::Resized);
        iced::Subscription::batch([keys, close, resized])
    }

    pub fn view(&self) -> Element<'_, Message> {
        let p = self.palette;
        let editor = editor::view(&self.tabs[self.active], self.settings, &p);
        let mut page = column![
            tabbar::view(&self.tabs, self.active, self.closing, self.maximized, &p),
            editor
        ];
        if let Some(find) = &self.find {
            let count = find::matches(&self.tabs[self.active].content.text(), &find.query).len();
            page = page.push(findbar::view(find, count, &p));
        }
        let page = page.push(statusbar::view(&self.tabs[self.active], self.notice.as_deref(), &p));
        let mut layers = stack![page, resize_handles()];
        if let Some(open) = &self.open_palette {
            layers = layers.push(palette_ui::view(open, &p));
        }
        if self.about {
            layers = layers.push(about::view(&p));
        }
        layers.into()
    }
}

/// The message a key press stands for. `captured` is true when a widget (a text field) already
/// handled it: only Esc still counts then, so Ctrl+Z inside the find bar stays the field's own.
fn shortcut(key: &iced::keyboard::Key, modifiers: iced::keyboard::Modifiers, captured: bool) -> Option<Message> {
    use iced::keyboard::{Key, key::Named};
    if let Key::Named(Named::Escape) = key {
        return Some(Message::PaletteClose);
    }
    if captured {
        return None;
    }
    if modifiers.alt() && !modifiers.command() {
        return match key.as_ref() {
            Key::Character(c) if c.eq_ignore_ascii_case("t") => Some(Message::Run(Command::ChangeTheme)),
            Key::Character(c) if c.eq_ignore_ascii_case("z") => Some(Message::Run(Command::ToggleWrap)),
            _ => None,
        };
    }
    match key.as_ref() {
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("k") => {
            Some(Message::Run(Command::ChangeSyntax))
        }
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("l") => Some(Message::ToggleGutter),
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("p") => Some(Message::OpenPalette),
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("z") => Some(if modifiers.shift() {
            Message::Redo
        } else {
            Message::Undo
        }),
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("y") => Some(Message::Redo),
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("f") => Some(Message::FindOpen(false)),
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("h") => Some(Message::FindOpen(true)),
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("o") => Some(Message::OpenDialog),
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("n") => Some(Message::NewTab),
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("w") => Some(Message::CloseActive),
        Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("s") => Some(if modifiers.shift() {
            Message::SaveAs
        } else {
            Message::Save
        }),
        Key::Named(Named::Tab) if modifiers.command() => Some(Message::NextTab),
        Key::Named(Named::ArrowUp) => Some(Message::PaletteMove(-1)),
        Key::Named(Named::ArrowDown) => Some(Message::PaletteMove(1)),
        _ => None,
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
        let (mut app, _) = App::with_config(Config::default(), None);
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
        let (mut app, _) = App::with_config(Config::default(), None);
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
        let (mut app, _) = App::with_config(Config::default(), None);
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
        let (mut app, _) = App::with_config(Config::default(), None);
        app.open_path(dir.join("b.bin"));
        let _ = app.save(0);
        let _ = app.save_as(0);
        assert_eq!(fs::read(dir.join("b.bin")).unwrap(), b"ab\0cd");
        assert!(app.notice.as_deref().unwrap().contains("solo lectura"));
    }

    #[test]
    fn closing_a_dirty_tab_asks_and_discarding_leaves_one_empty_tab() {
        let (mut app, _) = App::with_config(Config::default(), None);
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
        let (mut app, _) = App::with_config(Config::default(), None);
        app.open_path(dir.join("a.txt"));
        app.open_path(dir.join("a.txt"));
        app.tabs[1].dirty = true;
        let _ = app.update(Message::CloseTab(1));
        let _ = app.update(Message::CloseSave(1));
        assert_eq!((app.tabs.len(), app.closing), (1, None));
    }

    fn app_with(dir: &str, name: &str, content: &[u8]) -> App {
        let dir = scratch(dir);
        fs::write(dir.join(name), content).unwrap();
        let (mut app, _) = App::with_config(Config::default(), None);
        app.open_path(dir.join(name));
        app
    }

    fn search(app: &mut App, query: &str, with: &str) {
        let _ = app.update(Message::FindOpen(true));
        let _ = app.update(Message::FindQuery(query.into()));
        let _ = app.update(Message::ReplaceText(with.into()));
    }

    #[test]
    fn replace_all_rewrites_every_match_and_marks_the_buffer_dirty() {
        let mut app = app_with("rall", "a.txt", b"foo Foo\n");
        search(&mut app, "foo", "bar");
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.tabs[0].content.text(), "bar bar\n");
        assert!(app.tabs[0].dirty);
        assert_eq!(app.notice.as_deref(), Some("2 reemplazos"));
    }

    #[test]
    fn replace_all_with_an_empty_search_changes_nothing() {
        let mut app = app_with("rempty", "a.txt", b"abc\n");
        search(&mut app, "", "x");
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.tabs[0].content.text(), "abc\n");
        assert!(!app.tabs[0].dirty);
    }

    #[test]
    fn replace_all_does_not_touch_a_read_only_buffer() {
        let mut app = app_with("rro", "b.bin", b"a\0a");
        search(&mut app, "a", "z");
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.tabs[0].content.text(), "a\0a");
    }

    #[test]
    fn typing_a_search_selects_the_first_match_and_next_moves_on() {
        let mut app = app_with("sel", "a.txt", b"one two\ntwo\n");
        search(&mut app, "two", "");
        assert_eq!(app.tabs[0].content.selection().as_deref(), Some("two"));
        assert_eq!(app.tabs[0].content.cursor().position.line, 0);
        let _ = app.update(Message::FindNext);
        assert_eq!(app.tabs[0].content.cursor().position.line, 1);
    }

    #[test]
    fn replace_one_replaces_the_selected_match_and_moves_to_the_next() {
        let mut app = app_with("r1", "a.txt", b"a a a\n");
        search(&mut app, "a", "b");
        let _ = app.update(Message::ReplaceOne);
        assert_eq!(app.tabs[0].content.text(), "b a a\n");
        assert_eq!(app.tabs[0].content.selection().as_deref(), Some("a"));
    }

    fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            let _ = app.update(Message::Edit(text_editor::Action::Edit(text_editor::Edit::Insert(c))));
        }
    }

    #[test]
    fn typing_a_run_is_one_undo_step_and_redo_brings_it_back() {
        let (mut app, _) = App::with_config(Config::default(), None);
        type_text(&mut app, "abc");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].content.text(), "");
        let _ = app.update(Message::Redo);
        assert_eq!(app.tabs[0].content.text(), "abc");
    }

    #[test]
    fn moving_the_cursor_splits_typing_into_two_undo_steps() {
        let (mut app, _) = App::with_config(Config::default(), None);
        type_text(&mut app, "a");
        let _ = app.update(Message::Edit(text_editor::Action::Move(text_editor::Motion::Home)));
        type_text(&mut app, "b");
        assert_eq!(app.tabs[0].content.text(), "ba");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].content.text(), "a");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].content.text(), "");
    }

    #[test]
    fn replace_all_can_be_undone() {
        let mut app = app_with("undo-rall", "a.txt", b"foo\n");
        search(&mut app, "foo", "bar");
        let _ = app.update(Message::ReplaceAll);
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].content.text(), "foo\n");
    }

    #[test]
    fn undo_does_nothing_on_a_read_only_buffer() {
        let mut app = app_with("undo-ro", "b.bin", b"a\0b");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].content.text(), "a\0b");
        assert!(!app.tabs[0].dirty);
    }

    #[test]
    fn choosing_a_theme_applies_it_and_saves_it() {
        let file = scratch("theme").join("cfg").join("config.toml");
        let (mut app, _) = App::with_config(Config::default(), Some(file.clone()));
        app.open_palette = Some(palette::Open::new(Step::Theme));
        let _ = app.run_palette(1);
        assert_eq!(app.variant, Variant::Light);
        assert_eq!(config::parse(&fs::read_to_string(&file).unwrap()).theme, Variant::Light);
    }

    #[test]
    fn a_config_that_cannot_be_written_is_reported_not_fatal() {
        let (mut app, _) = App::with_config(Config::default(), Some(PathBuf::from("/proc/michi/config.toml")));
        app.open_palette = Some(palette::Open::new(Step::Theme));
        let _ = app.run_palette(1);
        assert_eq!(app.variant, Variant::Light);
        assert!(
            app.notice
                .as_deref()
                .unwrap()
                .starts_with("No se pudo guardar la configuración")
        );
    }

    #[test]
    fn a_path_that_cannot_open_does_not_stop_the_others() {
        let dir = scratch("cli");
        fs::write(dir.join("a.txt"), "a").unwrap();
        fs::write(dir.join("b.txt"), "b").unwrap();
        let (mut app, _) = App::with_config(Config::default(), None);
        app.open_all(vec![dir.join("a.txt"), dir.join("missing.txt"), dir.join("b.txt")]);
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active, 1);
        assert!(app.notice.as_deref().unwrap().contains("missing.txt"));
    }

    #[test]
    fn replace_one_can_be_undone() {
        let mut app = app_with("undo-r1", "a.txt", b"a a\n");
        search(&mut app, "a", "b");
        let _ = app.update(Message::ReplaceOne);
        assert_eq!(app.tabs[0].content.text(), "b a\n");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].content.text(), "a a\n");
    }

    fn dirty_tab(app: &mut App, text: &str) {
        let mut b = Buffer::empty();
        b.content = text_editor::Content::with_text(text);
        b.dirty = true;
        app.tabs.push(b);
    }

    #[test]
    fn the_close_prompt_stays_with_its_tab_when_another_tab_closes() {
        let (mut app, _) = App::with_config(Config::default(), None);
        dirty_tab(&mut app, "b");
        dirty_tab(&mut app, "precious");
        let _ = app.update(Message::CloseTab(1));
        let _ = app.update(Message::CloseTab(0)); // the clean start tab goes away
        assert_eq!(app.closing, Some(0));
        assert_eq!(app.tabs[0].content.text(), "b");
    }

    #[test]
    fn closing_the_window_with_unsaved_work_asks_about_that_tab() {
        let (mut app, _) = App::with_config(Config::default(), None);
        dirty_tab(&mut app, "unsaved");
        let _ = app.update(Message::WindowClose);
        assert_eq!((app.closing, app.active), (Some(1), 1));
    }

    #[test]
    fn the_encoding_label_offers_both_reopening_and_saving() {
        let (mut app, _) = App::with_config(Config::default(), None);
        let _ = app.update(Message::PickEncoding);
        assert_eq!(app.open_palette.as_ref().unwrap().step, Step::EncodingChoice);
        let _ = app.update(Message::PaletteRun(0));
        assert_eq!(app.open_palette.as_ref().unwrap().step, Step::ReopenEncoding);
    }

    #[test]
    fn saving_a_read_only_view_with_another_encoding_changes_nothing() {
        let (mut app, _) = App::with_config(Config::default(), None);
        app.tabs[0].read_only = true;
        let _ = app.show_palette(Step::SaveEncoding);
        let _ = app.run_palette(1);
        assert!(!app.tabs[0].dirty);
    }

    #[test]
    fn the_palette_shows_every_command_and_encoding_without_scrolling() {
        assert!(palette_ui::ROWS >= Command::ALL.len());
        assert!(palette_ui::ROWS >= palette::ENCODINGS.len());
    }

    #[test]
    fn escape_closes_even_when_a_text_field_handled_it() {
        use iced::keyboard::{Key, Modifiers, key::Named};
        let esc = Key::Named(Named::Escape);
        assert!(matches!(
            shortcut(&esc, Modifiers::empty(), true),
            Some(Message::PaletteClose)
        ));
        let z = Key::Character("z".into());
        assert!(
            shortcut(&z, Modifiers::COMMAND, true).is_none(),
            "a field's own Ctrl+Z is not ours"
        );
        assert!(matches!(shortcut(&z, Modifiers::COMMAND, false), Some(Message::Undo)));
    }

    #[test]
    fn alt_t_alt_z_and_ctrl_k_run_their_commands() {
        use iced::keyboard::{Key, Modifiers};
        let key = |c: &str, m| shortcut(&Key::Character(c.into()), m, false);
        assert!(matches!(
            key("z", Modifiers::ALT),
            Some(Message::Run(Command::ToggleWrap))
        ));
        assert!(matches!(
            key("t", Modifiers::ALT),
            Some(Message::Run(Command::ChangeTheme))
        ));
        assert!(matches!(
            key("k", Modifiers::COMMAND),
            Some(Message::Run(Command::ChangeSyntax))
        ));
    }

    #[test]
    fn the_wrap_shortcut_toggles_word_wrap() {
        let (mut app, _) = App::with_config(Config::default(), None);
        let _ = app.update(Message::Run(Command::ToggleWrap));
        assert!(app.settings.wrap);
    }

    #[test]
    fn about_opens_from_its_command_and_escape_closes_it() {
        let (mut app, _) = App::with_config(Config::default(), None);
        let _ = app.update(Message::Run(Command::About));
        assert!(app.about);
        let _ = app.update(Message::PaletteClose);
        assert!(!app.about);
    }
}
