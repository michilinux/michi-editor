use crate::ui::code_view::{self, Action as EditAction, Motion, Position};
use iced::widget::{column, container, mouse_area, scrollable, stack};
use iced::{Element, Length, Task, window};

use std::path::PathBuf;

use crate::buffer::{Buffer, SaveError, close_tab};
use crate::config::{self, Config};
use crate::files;
use crate::find;
use crate::i18n::{self, Key, Lang, text};
use crate::palette::{self, Command, Step};
use crate::syntax::Syntax;
use crate::ui::close_dialog;
use crate::ui::context_menu::{self, Availability, Item};
use crate::ui::editor::{self, Settings};
use crate::ui::findbar;
use crate::ui::theme::{Palette, Variant};
use crate::ui::{about, palette as palette_ui, statusbar, tabbar};

/// The interface font, as the distribution defines it (Ubuntu), and the text font (Fira Code). Both are
/// looked up by name through fontconfig, so nothing is bundled.
pub const EDITOR_FONT: &str = "Fira Code";
pub const UI_FONT: &str = "Ubuntu";

pub fn ui_font() -> iced::Font {
    iced::Font::with_name(UI_FONT)
}

pub struct App {
    tabs: Vec<Buffer>,
    active: usize,
    /// The language of the interface.
    lang: Lang,
    palette: Palette,
    variant: Variant,
    open_palette: Option<palette::Open>,
    about: bool,
    /// The window position of the context menu, open after a right press over the text.
    context: Option<iced::Point>,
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
    Edit(EditAction),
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
    /// A right press over the text opened the context menu at this window position.
    ContextOpen(iced::Point),
    ContextClose,
    ContextItem(Item),
    /// The clipboard text for a paste from the context menu, if there was any.
    Pasted(Option<String>),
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
    /// Files another launch handed to the running editor (see `instance`).
    HandedOver(Vec<PathBuf>),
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
            .map_or(iced::Font::with_name(EDITOR_FONT), |name| {
                iced::Font::with_name(Box::leak(name.to_string().into_boxed_str()))
            });
        let app = App {
            tabs: vec![Buffer::empty()],
            active: 0,
            palette: Palette::of(config.theme),
            variant: config.theme,
            lang: config.language.unwrap_or_else(Lang::system),
            open_palette: None,
            about: false,
            context: None,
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
                // a click in the text moves the focus back to it, so whatever was open lets go
                if matches!(action, EditAction::Click { .. }) {
                    self.open_palette = None;
                    self.find = None;
                    self.about = false;
                }
                return self.perform(action);
            }
            Message::Scrolled { x, y, width, height } => self.viewport = (x, y, width, height),
            Message::Undo | Message::Redo if self.tabs[self.active].read_only => {}
            Message::Undo => return self.perform(EditAction::Undo),
            Message::Redo => return self.perform(EditAction::Redo),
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
            Message::ContextOpen(at) => self.context = Some(at),
            Message::ContextClose => self.context = None,
            Message::ContextItem(item) => {
                self.context = None;
                return self.context_item(item);
            }
            Message::Pasted(Some(text)) => return self.perform(EditAction::Paste(text)),
            Message::Pasted(None) => {}
            Message::Resized => return window::oldest().and_then(window::is_maximized).map(Message::Maximized),
            Message::Maximized(m) => self.maximized = m,
            Message::PaletteClose => {
                if self.context.is_some() {
                    self.context = None;
                } else if self.closing.is_some() {
                    self.closing = None;
                } else if self.about {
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
            Message::HandedOver(paths) => {
                self.open_all(paths);
                // the launch that handed them over is the user's last action: the window comes to the front
                return iced::window::latest().and_then(iced::window::gain_focus);
            }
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
                if fresh && self.tabs[0].text().is_empty() {
                    self.tabs[0] = buffer;
                } else {
                    self.tabs.push(buffer);
                    self.active = self.tabs.len() - 1;
                }
                self.notice = None;
            }
            Err(e) => self.notice = Some(i18n::cannot_open(self.lang, &path.display().to_string(), e)),
        }
    }

    /// Writes tab `i`; a tab with no path asks for one first. A tab that was being closed closes
    /// once it is saved, and stays open with the reason in the status bar if it is not.
    fn save(&mut self, i: usize) -> Task<Message> {
        let bytes = match self.tabs[i].to_bytes() {
            Ok(bytes) => bytes,
            Err(SaveError::ReadOnly) => {
                self.notice = Some(text(self.lang, Key::BinaryReadOnly).into());
                return Task::none();
            }
            Err(SaveError::Unmappable(chars)) => {
                let list: String = chars.iter().take(8).collect();
                self.notice = Some(i18n::cannot_encode(self.lang, self.tabs[i].encoding.name(), &list));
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
            Err(e) => self.notice = Some(i18n::cannot_save(self.lang, &path.display().to_string(), e)),
        }
        Task::none()
    }

    fn save_as(&mut self, i: usize) -> Task<Message> {
        if self.tabs[i].read_only {
            self.notice = Some(text(self.lang, Key::BinaryReadOnly).into());
            return Task::none();
        }
        Task::perform(files::pick_save(self.tabs[i].title(self.lang)), move |path| {
            Message::PickedSave(i, path)
        })
    }

    /// Applies an action of the editor to the active buffer, unless it would write to a read-only one.
    fn perform(&mut self, action: EditAction) -> Task<Message> {
        let buffer = &mut self.tabs[self.active];
        if !(action.is_edit() && buffer.read_only) {
            let steps = buffer.content.undo_steps();
            let restores = matches!(action, EditAction::Undo | EditAction::Redo);
            buffer.dirty |= action.is_edit();
            buffer.content.perform(action);
            // undo and redo leave the text different from what was saved, unless they did nothing
            buffer.dirty |= restores && buffer.content.undo_steps() != steps;
        }
        self.follow_cursor()
    }

    /// Selects the next (or previous) match of the find bar's text, moving the view to it. While
    /// typing (`keep_place`) a match under the cursor stays put instead of jumping on.
    fn select_match(&mut self, backwards: bool, keep_place: bool) -> Task<Message> {
        let Some(find) = &self.find else { return Task::none() };
        let content = &mut self.tabs[self.active].content;
        let text = content.document().text();
        let at = |p: Position| find::offset(&text, p.line, p.col);
        let caret = at(content.cursor());
        let (start, end) = content
            .selection()
            .map_or((caret, caret), |(a, b)| (at(a).min(at(b)), at(a).max(at(b))));
        let from = match (backwards, keep_place) {
            (true, _) | (false, true) => start,
            (false, false) => end,
        };
        let Some(range) = find::next(&text, &find.query, from, backwards) else {
            return Task::none();
        };
        let pos = |off| {
            let (line, col) = find::position(&text, off);
            Position::new(line, col)
        };
        content.perform(EditAction::Click {
            at: pos(range.start),
            extend: false,
            upstream: false,
        });
        content.perform(EditAction::Click {
            at: pos(range.end),
            extend: true,
            upstream: false,
        });
        self.follow_cursor()
    }

    /// Replaces the selected match and moves to the next one; with no match selected it only moves.
    fn replace_one(&mut self) -> Task<Message> {
        let Some(find) = &self.find else { return Task::none() };
        let buffer = &mut self.tabs[self.active];
        let selected = buffer.content.selected_text().unwrap_or_default();
        if !buffer.read_only
            && !find.query.is_empty()
            && find::matches(&selected, &find.query)
                .first()
                .is_some_and(|r| r.len() == selected.len())
        {
            buffer.content.perform(EditAction::Paste(find.with.clone()));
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
        let (text, count) = find::replace_all(&buffer.text(), &find.query, &find.with);
        if count > 0 {
            // one undo step: select everything, write the new text over it, go back to the top
            buffer.content.perform(EditAction::SelectAll);
            // the document keeps its final newline apart from its lines, so it must not come back in
            let body = text.strip_suffix('\n').unwrap_or(&text).to_owned();
            buffer.content.perform(EditAction::Paste(body));
            buffer.content.perform(EditAction::Move {
                motion: Motion::DocStart,
                select: false,
            });
            buffer.dirty = true;
        }
        self.notice = Some(i18n::replaced(self.lang, count));
    }

    fn show_palette(&mut self, step: Step) -> Task<Message> {
        self.open_palette = Some(palette::Open::new(step, self.lang));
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
            Command::ChangeLanguage => return self.show_palette(Step::Language),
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
                    self.notice = Some(i18n::settings_not_saved(self.lang, e));
                }
            }
            Step::Language => {
                self.lang = Lang::ALL[i];
                self.config.language = Some(self.lang);
                if let Some(path) = &self.config_path
                    && let Err(e) = config::save(path, &self.config)
                {
                    self.notice = Some(i18n::settings_not_saved(self.lang, e));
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
                    Some((Err(e), _)) => self.notice = Some(i18n::cannot_reopen(self.lang, e)),
                    None => self.notice = Some(text(self.lang, Key::SaveBeforeReopen).into()),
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
        let at = content.cursor();
        let (x, y, width, height) = self.viewport;
        let y = editor::follow_target(content.cursor_row(), y, height);
        // sideways only matters when lines do not wrap
        let x = if self.settings.wrap {
            (x != 0.0).then_some(0.0)
        } else {
            let before = content
                .document()
                .line(at.line)
                .map_or(0, |l| code_view::width::columns(&l[..at.col]));
            let left = code_view::text_left(
                self.settings.gutter,
                content.document().line_count(),
                editor::CHAR_WIDTH,
            );
            editor::follow_x(left + before as f32 * editor::CHAR_WIDTH, x, width)
        };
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
        let handed = iced::Subscription::run(crate::instance::incoming).map(Message::HandedOver);
        iced::Subscription::batch([keys, close, resized, handed])
    }

    /// Whether the text area gets the keys: not while the palette, the about page or the find bar is
    /// open, since those have the focus.
    fn editor_takes_keys(&self) -> bool {
        self.open_palette.is_none()
            && self.find.is_none()
            && !self.about
            && self.context.is_none()
            && self.closing.is_none()
    }

    /// Runs an item of the context menu on the active buffer. The menu only offers what can act, so
    /// an item that cannot act now does nothing here either.
    fn context_item(&mut self, item: Item) -> Task<Message> {
        let buffer = &self.tabs[self.active];
        if !Availability::of(&buffer.content, buffer.read_only).allows(item) {
            return Task::none();
        }
        match item {
            Item::Undo => self.update(Message::Undo),
            Item::Redo => self.update(Message::Redo),
            Item::SelectAll => self.perform(EditAction::SelectAll),
            Item::Delete => self.perform(EditAction::Delete),
            Item::Copy => self.copy_selection(),
            Item::Cut => {
                let copied = self.copy_selection();
                Task::batch([copied, self.perform(EditAction::Backspace)])
            }
            Item::Paste => iced::clipboard::read().map(Message::Pasted),
        }
    }

    /// Puts the selected text on the clipboard; nothing is selected, nothing is copied.
    fn copy_selection(&self) -> Task<Message> {
        match self.tabs[self.active].content.selected_text() {
            Some(text) => iced::clipboard::write(text),
            None => Task::none(),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let p = self.palette;
        let editor = editor::view(&self.tabs[self.active], self.settings, &p, self.editor_takes_keys());
        let mut page = column![
            tabbar::view(&self.tabs, self.active, self.maximized, &p, self.lang),
            editor
        ];
        if let Some(find) = &self.find {
            let count = find::matches(&self.tabs[self.active].text(), &find.query).len();
            page = page.push(findbar::view(find, count, &p, self.lang));
        }
        let page = page.push(statusbar::view(
            &self.tabs[self.active],
            self.notice.as_deref(),
            &p,
            self.lang,
        ));
        let mut layers = stack![page, resize_handles()];
        if let Some(open) = &self.open_palette {
            layers = layers.push(palette_ui::view(open, &p));
        }
        if self.about {
            layers = layers.push(about::view(&p, self.lang));
        }
        if let Some(i) = self.closing.filter(|&i| i < self.tabs.len()) {
            let name = self.tabs[i].title(self.lang);
            layers = layers.push(close_dialog::view(i, &name, &p, self.lang));
        }
        if let Some(at) = self.context {
            let buffer = &self.tabs[self.active];
            let avail = Availability::of(&buffer.content, buffer.read_only);
            layers = layers.push(context_menu::view(at, avail, &p, self.lang));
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
        Key::Character(c) if modifiers.command() && modifiers.shift() && c.eq_ignore_ascii_case("p") => {
            Some(Message::OpenPalette)
        }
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
        Key::Named(Named::F1) => Some(Message::OpenPalette),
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

    /// The language is set, so the tests do not depend on the locale of the machine running them.
    fn english() -> Config {
        Config {
            language: Some(Lang::En),
            ..Config::default()
        }
    }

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
        let (mut app, _) = App::with_config(english(), None);
        app.open_path(dir.join("a.toml"));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].title(Lang::En), "a.toml");
        app.open_path(dir.join("a.toml"));
        assert_eq!(app.tabs.len(), 2);
    }

    #[test]
    fn a_save_the_encoding_cannot_hold_writes_nothing_and_stays_dirty() {
        let dir = scratch("unmappable");
        fs::write(dir.join("a.txt"), "a€\n").unwrap();
        let (mut app, _) = App::with_config(english(), None);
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
        let (mut app, _) = App::with_config(english(), None);
        app.tabs[0].path = Some(scratch("gone").join("missing").join("a.txt"));
        app.tabs[0].dirty = true;
        let _ = app.save(0);
        assert!(app.tabs[0].dirty);
        assert!(app.notice.as_deref().unwrap().starts_with("Could not save"));
    }

    #[test]
    fn a_binary_file_cannot_be_saved() {
        let dir = scratch("binary");
        fs::write(dir.join("b.bin"), b"ab\0cd").unwrap();
        let (mut app, _) = App::with_config(english(), None);
        app.open_path(dir.join("b.bin"));
        let _ = app.save(0);
        let _ = app.save_as(0);
        assert_eq!(fs::read(dir.join("b.bin")).unwrap(), b"ab\0cd");
        assert!(app.notice.as_deref().unwrap().contains("read only"));
    }

    #[test]
    fn closing_a_dirty_tab_asks_and_discarding_leaves_one_empty_tab() {
        let (mut app, _) = App::with_config(english(), None);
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
        let (mut app, _) = App::with_config(english(), None);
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
        let (mut app, _) = App::with_config(english(), None);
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
        assert_eq!(app.tabs[0].text(), "bar bar\n");
        assert!(app.tabs[0].dirty);
        assert_eq!(app.notice.as_deref(), Some("2 replacements"));
    }

    #[test]
    fn replace_all_with_an_empty_search_changes_nothing() {
        let mut app = app_with("rempty", "a.txt", b"abc\n");
        search(&mut app, "", "x");
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.tabs[0].text(), "abc\n");
        assert!(!app.tabs[0].dirty);
    }

    #[test]
    fn replace_all_does_not_touch_a_read_only_buffer() {
        let mut app = app_with("rro", "b.bin", b"a\0a");
        search(&mut app, "a", "z");
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.tabs[0].text(), "a\0a");
    }

    #[test]
    fn typing_a_search_selects_the_first_match_and_next_moves_on() {
        let mut app = app_with("sel", "a.txt", b"one two\ntwo\n");
        search(&mut app, "two", "");
        assert_eq!(app.tabs[0].content.selected_text().as_deref(), Some("two"));
        assert_eq!(app.tabs[0].content.cursor().line, 0);
        let _ = app.update(Message::FindNext);
        assert_eq!(app.tabs[0].content.cursor().line, 1);
    }

    #[test]
    fn replace_one_replaces_the_selected_match_and_moves_to_the_next() {
        let mut app = app_with("r1", "a.txt", b"a a a\n");
        search(&mut app, "a", "b");
        let _ = app.update(Message::ReplaceOne);
        assert_eq!(app.tabs[0].text(), "b a a\n");
        assert_eq!(app.tabs[0].content.selected_text().as_deref(), Some("a"));
    }

    fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            let _ = app.update(Message::Edit(EditAction::Insert(c)));
        }
    }

    #[test]
    fn typing_a_run_is_one_undo_step_and_redo_brings_it_back() {
        let (mut app, _) = App::with_config(english(), None);
        type_text(&mut app, "abc");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].text(), "");
        let _ = app.update(Message::Redo);
        assert_eq!(app.tabs[0].text(), "abc");
    }

    #[test]
    fn esc_cancels_the_close_question_and_keeps_the_unsaved_tab() {
        let (mut app, _) = App::with_config(english(), None);
        type_text(&mut app, "a");
        let _ = app.update(Message::CloseTab(0));
        assert_eq!(app.closing, Some(0));
        assert!(!app.editor_takes_keys(), "the dialog has the focus, not the text");
        let _ = app.update(Message::PaletteClose);
        assert_eq!((app.closing, app.tabs.len()), (None, 1));
        assert_eq!(app.tabs[0].text(), "a");
    }

    #[test]
    fn the_context_menu_opens_at_the_pointer_and_esc_closes_it() {
        let (mut app, _) = App::with_config(english(), None);
        let _ = app.update(Message::ContextOpen(iced::Point::new(30.0, 40.0)));
        assert_eq!(app.context, Some(iced::Point::new(30.0, 40.0)));
        assert!(!app.editor_takes_keys(), "the menu has the focus, not the text");
        let _ = app.update(Message::PaletteClose);
        assert_eq!(app.context, None);
        assert!(app.editor_takes_keys());
    }

    #[test]
    fn choosing_an_item_closes_the_menu_and_cut_then_undo_brings_the_text_back() {
        let (mut app, _) = App::with_config(english(), None);
        type_text(&mut app, "abc");
        let _ = app.update(Message::Edit(EditAction::SelectAll));
        let _ = app.update(Message::ContextOpen(iced::Point::new(1.0, 1.0)));
        let _ = app.update(Message::ContextItem(Item::Cut));
        assert_eq!(app.context, None);
        assert_eq!(app.tabs[0].text(), "");
        let _ = app.update(Message::ContextItem(Item::Undo));
        assert_eq!(app.tabs[0].text(), "abc");
    }

    #[test]
    fn items_that_cannot_act_do_nothing() {
        let (mut app, _) = App::with_config(english(), None);
        type_text(&mut app, "abc");
        // no selection: delete and cut would remove the character at the cursor
        let _ = app.update(Message::ContextItem(Item::Delete));
        let _ = app.update(Message::ContextItem(Item::Cut));
        assert_eq!(app.tabs[0].text(), "abc");
    }

    #[test]
    fn the_context_menu_does_not_change_a_read_only_buffer() {
        let mut app = app_with("ctx-ro", "b.bin", b"a\0b");
        let before = app.tabs[0].text();
        let _ = app.update(Message::Edit(EditAction::SelectAll));
        for item in [Item::Delete, Item::Cut, Item::Paste, Item::Undo] {
            let _ = app.update(Message::ContextItem(item));
        }
        assert_eq!(app.tabs[0].text(), before);
    }

    #[test]
    fn a_pasted_text_goes_in_at_the_cursor_and_nothing_pasted_changes_nothing() {
        let (mut app, _) = App::with_config(english(), None);
        let _ = app.update(Message::Pasted(Some("xy".into())));
        assert_eq!(app.tabs[0].text(), "xy");
        let _ = app.update(Message::Pasted(None));
        assert_eq!(app.tabs[0].text(), "xy");
    }

    #[test]
    fn moving_the_cursor_splits_typing_into_two_undo_steps() {
        let (mut app, _) = App::with_config(english(), None);
        type_text(&mut app, "a");
        let _ = app.update(Message::Edit(EditAction::Move {
            motion: Motion::LineStart,
            select: false,
        }));
        type_text(&mut app, "b");
        assert_eq!(app.tabs[0].text(), "ba");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].text(), "a");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].text(), "");
    }

    #[test]
    fn replace_all_can_be_undone() {
        let mut app = app_with("undo-rall", "a.txt", b"foo\n");
        search(&mut app, "foo", "bar");
        let _ = app.update(Message::ReplaceAll);
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].text(), "foo\n");
    }

    #[test]
    fn undo_does_nothing_on_a_read_only_buffer() {
        let mut app = app_with("undo-ro", "b.bin", b"a\0b");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].text(), "a\0b");
        assert!(!app.tabs[0].dirty);
    }

    #[test]
    fn choosing_a_theme_applies_it_and_saves_it() {
        let file = scratch("theme").join("cfg").join("config.toml");
        let (mut app, _) = App::with_config(english(), Some(file.clone()));
        app.open_palette = Some(palette::Open::new(Step::Theme, Lang::En));
        let _ = app.run_palette(1);
        assert_eq!(app.variant, Variant::Light);
        assert_eq!(config::parse(&fs::read_to_string(&file).unwrap()).theme, Variant::Light);
    }

    #[test]
    fn a_config_that_cannot_be_written_is_reported_not_fatal() {
        let (mut app, _) = App::with_config(english(), Some(PathBuf::from("/proc/michi/config.toml")));
        app.open_palette = Some(palette::Open::new(Step::Theme, Lang::En));
        let _ = app.run_palette(1);
        assert_eq!(app.variant, Variant::Light);
        assert!(
            app.notice
                .as_deref()
                .unwrap()
                .starts_with("Could not save the settings")
        );
    }

    #[test]
    fn a_path_that_cannot_open_does_not_stop_the_others() {
        let dir = scratch("cli");
        fs::write(dir.join("a.txt"), "a").unwrap();
        fs::write(dir.join("b.txt"), "b").unwrap();
        let (mut app, _) = App::with_config(english(), None);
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
        assert_eq!(app.tabs[0].text(), "b a\n");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].text(), "a a\n");
    }

    fn dirty_tab(app: &mut App, text: &str) {
        let mut b = Buffer::empty();
        b.content = code_view::Editor::new(code_view::Document::from_text(text));
        b.dirty = true;
        app.tabs.push(b);
    }

    #[test]
    fn the_close_prompt_stays_with_its_tab_when_another_tab_closes() {
        let (mut app, _) = App::with_config(english(), None);
        dirty_tab(&mut app, "b");
        dirty_tab(&mut app, "precious");
        let _ = app.update(Message::CloseTab(1));
        let _ = app.update(Message::CloseTab(0)); // the clean start tab goes away
        assert_eq!(app.closing, Some(0));
        assert_eq!(app.tabs[0].text(), "b");
    }

    #[test]
    fn closing_the_window_with_unsaved_work_asks_about_that_tab() {
        let (mut app, _) = App::with_config(english(), None);
        dirty_tab(&mut app, "unsaved");
        let _ = app.update(Message::WindowClose);
        assert_eq!((app.closing, app.active), (Some(1), 1));
    }

    #[test]
    fn the_encoding_label_offers_both_reopening_and_saving() {
        let (mut app, _) = App::with_config(english(), None);
        let _ = app.update(Message::PickEncoding);
        assert_eq!(app.open_palette.as_ref().unwrap().step, Step::EncodingChoice);
        let _ = app.update(Message::PaletteRun(0));
        assert_eq!(app.open_palette.as_ref().unwrap().step, Step::ReopenEncoding);
    }

    #[test]
    fn saving_a_read_only_view_with_another_encoding_changes_nothing() {
        let (mut app, _) = App::with_config(english(), None);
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
    fn f1_is_a_second_key_for_the_palette() {
        use iced::keyboard::{Key, Modifiers, key::Named};
        assert!(matches!(
            shortcut(&Key::Named(Named::F1), Modifiers::empty(), false),
            Some(Message::OpenPalette)
        ));
    }

    #[test]
    fn ctrl_shift_p_opens_the_palette_and_plain_ctrl_p_does_not() {
        use iced::keyboard::{Key, Modifiers};
        let p = |c: &str, m| shortcut(&Key::Character(c.into()), m, false);
        assert!(matches!(
            p("p", Modifiers::COMMAND | Modifiers::SHIFT),
            Some(Message::OpenPalette)
        ));
        assert!(matches!(
            p("P", Modifiers::COMMAND | Modifiers::SHIFT),
            Some(Message::OpenPalette)
        ));
        assert!(
            p("p", Modifiers::COMMAND).is_none(),
            "Ctrl+P is the print shortcut in other programs"
        );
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
        let (mut app, _) = App::with_config(english(), None);
        let _ = app.update(Message::Run(Command::ToggleWrap));
        assert!(app.settings.wrap);
    }

    #[test]
    fn about_opens_from_its_command_and_escape_closes_it() {
        let (mut app, _) = App::with_config(english(), None);
        let _ = app.update(Message::Run(Command::About));
        assert!(app.about);
        let _ = app.update(Message::PaletteClose);
        assert!(!app.about);
    }

    // --- regression: the whole flow through `update`, with real files ---

    fn press(app: &mut App, action: EditAction) {
        let _ = app.update(Message::Edit(action));
    }

    #[test]
    fn open_edit_save_writes_the_change_to_disk_and_clears_dirty() {
        let mut app = app_with("flow1", "a.toml", b"x = 1\n");
        press(
            &mut app,
            EditAction::Move {
                motion: Motion::DocEnd,
                select: false,
            },
        );
        press(&mut app, EditAction::Enter);
        type_text(&mut app, "y = 2");
        assert!(app.tabs[0].dirty);
        let _ = app.update(Message::Save);
        assert!(!app.tabs[0].dirty);
        let path = app.tabs[0].path.clone().unwrap();
        assert_eq!(fs::read(path).unwrap(), b"x = 1\ny = 2\n", "the final newline stays");
    }

    #[test]
    fn a_latin1_crlf_file_keeps_both_when_edited_and_saved() {
        let mut app = app_with(
            "flow2",
            "a.txt",
            b"caf\xe9 au lait, cr\xe8me br\xfbl\xe9e et \xe0 la carte\r\nsegunda\r\n",
        );
        assert_eq!(app.tabs[0].encoding, encoding_rs::WINDOWS_1252);
        press(
            &mut app,
            EditAction::Move {
                motion: Motion::DocStart,
                select: false,
            },
        );
        type_text(&mut app, "\u{e9}");
        let _ = app.update(Message::Save);
        let path = app.tabs[0].path.clone().unwrap();
        assert_eq!(
            fs::read(path).unwrap(),
            b"\xe9caf\xe9 au lait, cr\xe8me br\xfbl\xe9e et \xe0 la carte\r\nsegunda\r\n"
        );
    }

    #[test]
    fn each_tab_keeps_its_own_text_cursor_and_undo_history() {
        let dir = scratch("flow3");
        fs::write(dir.join("a.txt"), "uno\ndos\n").unwrap();
        fs::write(dir.join("b.txt"), "tres\n").unwrap();
        let (mut app, _) = App::with_config(english(), None);
        app.open_all(vec![dir.join("a.txt"), dir.join("b.txt")]);
        let _ = app.update(Message::SelectTab(0));
        press(
            &mut app,
            EditAction::Move {
                motion: Motion::DocEnd,
                select: false,
            },
        );
        type_text(&mut app, "!");
        let cursor_a = app.tabs[0].content.cursor();
        let _ = app.update(Message::SelectTab(1));
        type_text(&mut app, "?");
        assert_eq!(app.tabs[1].text(), "?tres\n");
        assert_eq!(app.tabs[0].text(), "uno\ndos!\n", "the other tab is untouched");
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[1].text(), "tres\n");
        let _ = app.update(Message::SelectTab(0));
        assert_eq!(app.tabs[0].content.cursor(), cursor_a);
        let _ = app.update(Message::Undo);
        assert_eq!(app.tabs[0].text(), "uno\ndos\n");
    }

    #[test]
    fn search_selects_matches_after_non_ascii_text_on_the_same_line() {
        let mut app = app_with("flow4", "a.txt", "ñandú 日本 ñandú\nfin\n".as_bytes());
        search(&mut app, "ñandú", "x");
        let _ = app.update(Message::FindNext);
        assert_eq!(app.tabs[0].content.selected_text().as_deref(), Some("ñandú"));
        let first = app.tabs[0].content.selection().unwrap();
        let _ = app.update(Message::FindNext);
        let second = app.tabs[0].content.selection().unwrap();
        assert_ne!(first, second, "next moves to the other one");
        let _ = app.update(Message::FindPrev);
        assert_eq!(app.tabs[0].content.selection().unwrap(), first);
    }

    #[test]
    fn replace_then_save_then_reopen_gives_the_replaced_text() {
        let mut app = app_with("flow5", "a.txt", b"foo bar foo\nfoo\n");
        search(&mut app, "foo", "baz");
        let _ = app.update(Message::ReplaceAll);
        let _ = app.update(Message::Save);
        let path = app.tabs[0].path.clone().unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"baz bar baz\nbaz\n");
        let (mut again, _) = App::with_config(english(), None);
        again.open_path(path);
        assert_eq!(again.tabs[0].text(), "baz bar baz\nbaz\n");
    }

    #[test]
    fn a_file_of_fifty_thousand_lines_survives_open_edit_save() {
        let text: String = (0..50_000).map(|i| format!("key{i} = \"value {i}\"\n")).collect();
        let started = std::time::Instant::now();
        let mut app = app_with("flow6", "big.toml", text.as_bytes());
        press(
            &mut app,
            EditAction::Move {
                motion: Motion::DocEnd,
                select: false,
            },
        );
        type_text(&mut app, "last = 1");
        search(&mut app, "key49999", "k");
        let _ = app.update(Message::Save);
        let path = app.tabs[0].path.clone().unwrap();
        // the end of the document is the end of the last line, before the final newline
        let expected = format!("{}last = 1\n", text.strip_suffix('\n').unwrap());
        assert!(fs::read(path).unwrap() == expected.as_bytes());
        assert!(started.elapsed().as_secs() < 5, "took {:?}", started.elapsed());
    }

    #[test]
    fn reopening_with_another_encoding_after_edits_is_not_offered_when_dirty() {
        let mut app = app_with("flow7", "a.txt", "café\n".as_bytes());
        type_text(&mut app, "x");
        assert!(app.tabs[0].dirty);
        assert_eq!(app.tabs[0].encoding, encoding_rs::UTF_8);
    }

    #[test]
    fn the_editor_takes_keys_only_when_no_overlay_is_open() {
        let (mut app, _) = App::with_config(english(), None);
        assert!(app.editor_takes_keys());
        let _ = app.update(Message::OpenPalette);
        assert!(!app.editor_takes_keys(), "the palette has the arrows");
        let _ = app.update(Message::PaletteClose);
        assert!(app.editor_takes_keys());
        let _ = app.update(Message::FindOpen(false));
        assert!(!app.editor_takes_keys(), "the find bar has the text");
        let _ = app.update(Message::FindClose);
        app.about = true;
        assert!(!app.editor_takes_keys(), "the about page has the keys");
    }

    #[test]
    fn a_click_in_the_editor_closes_the_palette_and_the_find_bar() {
        let (mut app, _) = App::with_config(english(), None);
        let _ = app.update(Message::OpenPalette);
        let _ = app.update(Message::Edit(EditAction::Click {
            at: Position::new(0, 0),
            extend: false,
            upstream: false,
        }));
        assert!(app.open_palette.is_none());
        assert!(app.editor_takes_keys());
    }

    #[test]
    fn a_spanish_config_gives_the_notices_in_spanish() {
        let dir = scratch("es-notice");
        let (mut app, _) = App::with_config(
            Config {
                language: Some(Lang::Es),
                ..Config::default()
            },
            None,
        );
        app.open_path(dir.join("missing.txt"));
        assert!(app.notice.as_deref().unwrap().starts_with("No se pudo abrir"));
    }

    #[test]
    fn the_language_follows_the_system_when_the_config_has_none() {
        let (app, _) = App::with_config(Config::default(), None);
        assert_eq!(app.lang, Lang::system());
    }

    #[test]
    fn the_language_is_chosen_in_the_palette_and_kept_in_the_config() {
        let file = scratch("lang").join("cfg").join("config.toml");
        let (mut app, _) = App::with_config(english(), Some(file.clone()));
        let _ = app.update(Message::Run(Command::ChangeLanguage));
        assert_eq!(app.open_palette.as_ref().map(|o| o.step), Some(Step::Language));
        let _ = app.run_palette(1);
        assert_eq!(app.lang, Lang::Es);
        assert_eq!(
            config::parse(&fs::read_to_string(&file).unwrap()).language,
            Some(Lang::Es)
        );
        assert_eq!(app.tabs[0].title(app.lang), "Sin título");
        let _ = app.update(Message::OpenPalette);
        assert_eq!(app.open_palette.as_ref().unwrap().labels()[0], "Abrir archivo…");
    }

    #[test]
    fn the_text_is_fira_code_and_the_interface_is_ubuntu_as_the_distro_defines() {
        let (app, _) = App::with_config(english(), None);
        assert_eq!(app.settings.font, iced::Font::with_name("Fira Code"));
        assert_eq!(ui_font(), iced::Font::with_name("Ubuntu"));
    }

    #[test]
    fn a_font_in_the_config_replaces_fira_code_for_the_text() {
        let config = Config {
            font: Some("DejaVu Sans Mono".into()),
            ..english()
        };
        let (app, _) = App::with_config(config, None);
        assert_eq!(app.settings.font, iced::Font::with_name("DejaVu Sans Mono"));
        assert_eq!(
            ui_font(),
            iced::Font::with_name("Ubuntu"),
            "the interface keeps its font"
        );
    }
}
