//! Draws an `Editor` one `Paragraph` per logical line, creating only the ones near the viewport, and
//! turns key presses and mouse events into `Action`s.
//!
//! The widget is as tall and as wide as the whole document and sits inside iced's `scrollable`, which
//! keeps owning scrolling. What makes it cheap is `draw`: it receives the visible part of itself
//! (`viewport`) and asks the renderer for those rows only. `text_editor` instead hands the whole text
//! to cosmic-text, which shapes and lays out every line.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use iced::advanced::clipboard::{self, Clipboard};
use iced::advanced::input_method::{self, InputMethod};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::text::{self, Hit, Paragraph, Span, Text};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Shell, Widget, mouse};
use unicode_segmentation::UnicodeSegmentation;

use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::text::{Shaping, Wrapping};
use iced::{Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Size, alignment, window};

use super::document::Position;
use super::editor::{Action, Editor, Motion};
use super::highlight::Highlighter;
use super::width;
use super::wrap::breaks;
use crate::syntax::{Kind, Syntax};

/// Rows kept ready above and below the visible ones.
pub const MARGIN: usize = 20;
/// Left and top padding of the text.
pub const PAD: f32 = 12.0;
const CURSOR_WIDTH: f32 = 2.0;
/// Space on each side of the line numbers.
const GUTTER_PAD: f32 = 8.0;
/// The gutter never has fewer digits than this, so it does not widen at line 10 and 100.
const MIN_DIGITS: usize = 3;
const TAB: usize = 4;

/// Counters for the performance measurements; nothing in the widget reads them.
pub mod stats {
    use super::*;
    pub static CREATED: AtomicUsize = AtomicUsize::new(0);
    pub static PEAK_LIVE: AtomicUsize = AtomicUsize::new(0);
    pub static DRAWS: AtomicU64 = AtomicU64::new(0);
    pub static DRAW_NS: AtomicU64 = AtomicU64::new(0);
    pub static DRAW_NS_MAX: AtomicU64 = AtomicU64::new(0);
    pub static LAYOUTS: AtomicU64 = AtomicU64::new(0);
}

#[derive(Debug, Clone, Copy)]
pub struct Style {
    /// The colour of text outside any span.
    pub text: Color,
    pub cursor: Color,
    pub selection: Color,
    pub gutter_text: Color,
    pub gutter_background: Color,
    /// The colour of each kind of syntax span, in the order of `Kind`; text outside any span uses the
    /// theme's text colour.
    pub kinds: [Color; 6],
}

impl Style {
    fn color(&self, kind: Kind) -> Color {
        self.kinds[kind as usize]
    }

    /// Changes when any span colour does, so rows built with the old colours are built again.
    fn key(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for c in self.kinds {
            c.into_rgba8().hash(&mut hasher);
        }
        hasher.finish()
    }
}

fn digits(n: usize) -> usize {
    n.checked_ilog10().map_or(1, |d| d as usize + 1)
}

/// Width of the text area of the gutter: the digits of the biggest line number, at least three.
fn number_width(lines: usize, column: f32) -> f32 {
    digits(lines).max(MIN_DIGITS) as f32 * column
}

/// Where a text `width` wide starts so that it ends at the right end of an area that starts at
/// `left` and is `area` wide.
fn flush_right(left: f32, area: f32, width: f32) -> f32 {
    left + (area - width).max(0.0)
}

fn gutter_width(lines: usize, column: f32) -> f32 {
    number_width(lines, column) + 2.0 * GUTTER_PAD
}

/// Where the text starts, from the left edge of the widget, for a document of `lines` lines.
pub fn text_left(gutter: bool, lines: usize, column: f32) -> f32 {
    PAD + if gutter { gutter_width(lines, column) } else { 0.0 }
}

/// The paragraphs of the rows near the viewport, by line index. It holds at most the visible rows
/// plus `MARGIN` on each side because `retain` runs on every draw and drops the rest, which drops
/// each `Paragraph` and its cosmic-text buffer with it.
///
/// Each entry remembers a hash of the text it was built from. A line that was edited, or that moved
/// to another index because lines were inserted or removed above it, no longer matches its entry and
/// is built again, so no edit needs to tell the cache what it touched.
struct Cache<P> {
    rows: HashMap<usize, (u64, P)>,
}

fn fingerprint(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Identifies a row by its text and its colours. The spans come from the text and the state the line
/// starts in, so a line that did not change but whose colours did (a fence opened above it) is a
/// different row and gets built again.
fn row_fingerprint(text: &str, spans: &[(Range<usize>, Kind)], colors: u64) -> u64 {
    let mut hasher = DefaultHasher::new();
    colors.hash(&mut hasher);
    text.hash(&mut hasher);
    spans.hash(&mut hasher);
    hasher.finish()
}

/// The spans of a line that fall inside one of its visual rows, moved so they start at the row.
fn slice_spans(spans: &[(Range<usize>, Kind)], row: Range<usize>) -> Vec<(Range<usize>, Kind)> {
    spans
        .iter()
        .filter_map(|(r, kind)| {
            let (start, end) = (r.start.max(row.start), r.end.min(row.end));
            (start < end).then(|| (start - row.start..end - row.start, *kind))
        })
        .collect()
}

/// One visual row on screen: which line it belongs to and which bytes of it it shows.
#[derive(Debug, Clone)]
struct RowRef {
    vrow: usize,
    line: usize,
    range: Range<usize>,
    /// The last row of its line (the only one that ends at the line's end).
    last: bool,
}

/// The line cut into consecutive pieces, each with the kind of span it is or `None` for plain text.
/// Whatever a span claims, the pieces end on character boundaries inside the line and leave no gap.
fn pieces(line: &str, spans: &[(Range<usize>, Kind)]) -> Vec<(Range<usize>, Option<Kind>)> {
    let cut = |at: usize| {
        let mut at = at.min(line.len());
        while !line.is_char_boundary(at) {
            at -= 1;
        }
        at
    };
    let mut out = Vec::with_capacity(spans.len() * 2 + 1);
    let mut at = 0;
    for (range, kind) in spans {
        let (start, end) = (cut(range.start).max(at), cut(range.end));
        if end <= start {
            continue;
        }
        if start > at {
            out.push((at..start, None));
        }
        out.push((start..end, Some(*kind)));
        at = end;
    }
    if at < line.len() {
        out.push((at..line.len(), None));
    }
    out
}

impl<P> Cache<P> {
    fn new() -> Self {
        Cache { rows: HashMap::new() }
    }

    fn retain(&mut self, keep: Range<usize>) {
        self.rows.retain(|i, _| keep.contains(i));
    }

    fn get_or_create(&mut self, index: usize, fingerprint: u64, create: impl FnOnce() -> P) -> &P {
        let slot = match self.rows.entry(index) {
            Entry::Occupied(entry) => {
                let slot = entry.into_mut();
                if slot.0 != fingerprint {
                    stats::CREATED.fetch_add(1, Relaxed);
                    *slot = (fingerprint, create());
                }
                slot
            }
            Entry::Vacant(entry) => {
                stats::CREATED.fetch_add(1, Relaxed);
                entry.insert((fingerprint, create()))
            }
        };
        &slot.1
    }

    fn len(&self) -> usize {
        self.rows.len()
    }
}

/// The rows `first..last` that a vertical span of the content (`top` to `bottom`, in pixels from the
/// first row) touches, clamped to the `rows` that exist.
fn visible_rows(top: f32, bottom: f32, line_height: f32, rows: usize) -> (usize, usize) {
    let first = ((top.max(0.0) / line_height).floor() as usize).min(rows);
    let last = ((bottom.max(0.0) / line_height).ceil() as usize).min(rows);
    (first, last)
}

struct State<P> {
    cache: RefCell<Cache<P>>,
    /// The line numbers of the same rows, built the same lazy way.
    numbers: RefCell<Cache<P>>,
    highlighter: RefCell<Highlighter>,
    /// The width in columns the view wants rows wrapped at, from the last layout; the editor is told.
    want_cols: Cell<Option<usize>>,
    /// Width of one column of the monospace font, measured once.
    column: Cell<f32>,
    dragging: Cell<bool>,
    modifiers: Cell<Modifiers>,
    /// An input method is only asked for while the window has the keyboard.
    window_focused: Cell<bool>,
}

pub struct CodeView<'a, Message> {
    editor: &'a Editor,
    on_action: Box<dyn Fn(Action) -> Message + 'a>,
    /// Asked for the window position of a right press over the text.
    on_context: Option<Box<dyn Fn(Point) -> Message + 'a>>,
    font: Font,
    size: Pixels,
    line_height: f32,
    style: Style,
    syntax: Syntax,
    wrap: bool,
    gutter: bool,
    accepts_keys: bool,
}

impl<'a, Message> CodeView<'a, Message> {
    pub fn new(
        editor: &'a Editor,
        font: Font,
        size: impl Into<Pixels>,
        line_height: f32,
        style: Style,
        on_action: impl Fn(Action) -> Message + 'a,
    ) -> Self {
        CodeView {
            editor,
            on_action: Box::new(on_action),
            on_context: None,
            font,
            size: size.into(),
            line_height,
            style,
            syntax: Syntax::Plain,
            wrap: false,
            gutter: true,
            accepts_keys: true,
        }
    }

    /// Asks `on_context` with the window position of a right press over the text, so the application
    /// can open a menu there. The cursor does not move: the menu acts on the current selection.
    pub fn on_context_menu(mut self, on_context: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_context = Some(Box::new(on_context));
        self
    }

    /// Wraps lines at the width of the view. The scroll area should then scroll only vertically.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// Whether the widget takes the key presses. A widget with the focus elsewhere (a palette, a find bar)
    /// passes `false`, so the keys reach that one.
    pub fn accepts_keys(mut self, accepts: bool) -> Self {
        self.accepts_keys = accepts;
        self
    }

    /// Shows the line numbers (the default) or leaves their column out.
    pub fn gutter(mut self, gutter: bool) -> Self {
        self.gutter = gutter;
        self
    }

    /// Colours the text as `syntax`. Only the rows near the viewport are ever tokenized.
    pub fn syntax(mut self, syntax: Syntax) -> Self {
        self.syntax = syntax;
        self
    }

    fn text<T>(&self, content: T, width: f32) -> Text<T, Font> {
        Text {
            content,
            bounds: Size::new(width, self.line_height),
            size: self.size,
            line_height: text::LineHeight::Absolute(Pixels(self.line_height)),
            font: self.font,
            align_x: text::Alignment::Default,
            align_y: alignment::Vertical::Top,
            shaping: Shaping::Auto,
            wrapping: Wrapping::None,
        }
    }

    /// Where the text starts, from the left edge of the widget: past the gutter and a margin.
    fn left<P>(&self, state: &State<P>) -> f32 {
        text_left(self.gutter, self.editor.document().line_count(), state.column.get())
    }

    fn paragraph<P: Paragraph<Font = Font>>(&self, line: &str, column: f32, spans: &[(Range<usize>, Kind)]) -> P {
        let width = (width::columns(line) as f32 + 1.0) * column;
        let spans: Vec<Span<'_, (), Font>> = pieces(line, spans)
            .into_iter()
            .map(|(range, kind)| {
                let span = Span::new(&line[range]);
                match kind {
                    Some(kind) => span.color(self.style.color(kind)),
                    None => span,
                }
            })
            .collect();
        P::with_spans(self.text(spans.as_slice(), width))
    }

    /// The visual rows `keep` (clamped to the ones that exist), each with the line and the bytes of it.
    fn row_refs(&self, keep: Range<usize>) -> Vec<RowRef> {
        let doc = self.editor.document();
        let rows = self.editor.rows();
        let end = keep.end.min(rows.total());
        if keep.start >= end {
            return Vec::new();
        }
        let (mut line, mut sub) = rows.locate(doc, keep.start);
        let mut out = Vec::with_capacity(end - keep.start);
        let mut vrow = keep.start;
        while vrow < end && line < doc.line_count() {
            let text = doc.line(line).unwrap_or("");
            // the breaks of a line are worked out once for all the rows of it that are wanted
            let cuts = self.editor.wrap().map_or_else(Vec::new, |cols| breaks(text, cols));
            while sub <= cuts.len() && vrow < end {
                let start = if sub == 0 { 0 } else { cuts[sub - 1] };
                let stop = cuts.get(sub).copied().unwrap_or(text.len());
                out.push(RowRef {
                    vrow,
                    line,
                    range: start..stop,
                    last: sub == cuts.len(),
                });
                vrow += 1;
                sub += 1;
            }
            (line, sub) = (line + 1, 0);
        }
        out
    }

    /// Where, from the left of the text, the character at byte `byte` of the line starts, in the row
    /// `row` shows. The paragraph counts in grapheme clusters, and so does the editor. `None` when the
    /// row has no paragraph (it is not near the viewport).
    fn x_of<P: Paragraph<Font = Font>>(&self, state: &State<P>, row: &RowRef, byte: usize) -> Option<f32> {
        let line = self.editor.document().line(row.line)?;
        let cache = state.cache.borrow();
        let (_, paragraph) = cache.rows.get(&row.vrow)?;
        let byte = byte.clamp(row.range.start, row.range.end);
        let graphemes = line[row.range.start..byte].graphemes(true).count();
        Some(paragraph.grapheme_position(0, graphemes).map_or(0.0, |p| p.x))
    }

    /// Where, in document terms, a point in the widget's coordinates falls, and whether it is the end
    /// of a row that wraps on (the same position as the start of the next row, but meant on this one).
    /// Uses the cached paragraph of the row when there is one (every visible row has), and a
    /// throwaway one otherwise.
    fn position_at<P: Paragraph<Font = Font>>(
        &self,
        state: &State<P>,
        bounds: Rectangle,
        point: Point,
    ) -> (Position, bool) {
        let doc = self.editor.document();
        let rows = self.editor.rows();
        let vrow = (((point.y - bounds.y - PAD) / self.line_height).floor().max(0.0) as usize).min(rows.total() - 1);
        let Some(row) = self.row_refs(vrow..vrow + 1).pop() else {
            return (Position::default(), false);
        };
        let line = doc.line(row.line).unwrap_or("");
        let text = &line[row.range.clone()];
        let local = Point::new(point.x - bounds.x - self.left(state), self.line_height / 2.0);
        let hit = match state.cache.borrow().rows.get(&vrow) {
            Some((_, paragraph)) => paragraph.hit_test(local),
            None => self.paragraph::<P>(text, state.column.get(), &[]).hit_test(local),
        };
        let col = match hit {
            Some(Hit::CharOffset(i)) => row.range.start + i,
            None if local.x < 0.0 => row.range.start,
            None => row.range.end,
        };
        // a click at or past the end of a row that wraps on means the end of that row
        (
            doc.clamp(Position::new(row.line, col)),
            !row.last && col >= row.range.end,
        )
    }
}

/// What a key press asks for. Copying and pasting need the clipboard, which only the widget has.
#[derive(Debug, PartialEq)]
enum Keys {
    Actions(Vec<Action>),
    Copy,
    Cut,
    Paste,
    Ignore,
}

/// The editing meaning of a key press. `page` is how many lines a PageUp or PageDown moves.
fn keys(key: &Key, modifiers: Modifiers, text: Option<&str>, page: isize) -> Keys {
    let select = modifiers.shift();
    let word = modifiers.command();
    let motion = |m| Keys::Actions(vec![Action::Move { motion: m, select }]);
    let one = |a| Keys::Actions(vec![a]);
    // The text the platform gives is what the key types, whatever its name: with Num Lock on, the
    // numpad's 1 is End with the text "1". Shortcuts with Ctrl or Alt are never text.
    if !modifiers.command() && !modifiers.alt() {
        let typed: Vec<Action> = text
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_control())
            .map(Action::Insert)
            .collect();
        if !typed.is_empty() {
            return Keys::Actions(typed);
        }
    }
    match key.as_ref() {
        Key::Named(Named::ArrowLeft) => motion(if word { Motion::WordLeft } else { Motion::Left }),
        Key::Named(Named::ArrowRight) => motion(if word { Motion::WordRight } else { Motion::Right }),
        Key::Named(Named::ArrowUp) => motion(Motion::Up),
        Key::Named(Named::ArrowDown) => motion(Motion::Down),
        Key::Named(Named::Home) => motion(if word { Motion::DocStart } else { Motion::LineStart }),
        Key::Named(Named::End) => motion(if word { Motion::DocEnd } else { Motion::LineEnd }),
        Key::Named(Named::PageUp) => motion(Motion::Lines(-page)),
        Key::Named(Named::PageDown) => motion(Motion::Lines(page)),
        Key::Named(Named::Backspace) => one(if word { Action::BackspaceWord } else { Action::Backspace }),
        Key::Named(Named::Delete) => one(if word { Action::DeleteWord } else { Action::Delete }),
        Key::Named(Named::Enter) => one(Action::Enter),
        Key::Named(Named::Tab) if modifiers.command() || select => Keys::Ignore,
        Key::Named(Named::Tab) => Keys::Actions(vec![Action::Insert(' '); TAB]),
        Key::Character(c) if modifiers.command() => match c.to_ascii_lowercase().as_str() {
            "a" => one(Action::SelectAll),
            "c" => Keys::Copy,
            "x" => Keys::Cut,
            "v" => Keys::Paste,
            "z" => one(if select { Action::Redo } else { Action::Undo }),
            "y" => one(Action::Redo),
            _ => Keys::Ignore,
        },
        _ => Keys::Ignore,
    }
}

/// What an input method event asks the editor to do. Closing the input method abandons whatever it
/// was composing.
fn ime_actions(event: &input_method::Event) -> Vec<Action> {
    match event {
        input_method::Event::Opened => vec![],
        input_method::Event::Preedit(text, cursor) => vec![Action::Preedit {
            text: text.clone(),
            cursor: cursor.clone(),
        }],
        input_method::Event::Commit(text) => vec![Action::Commit(text.clone())],
        input_method::Event::Closed => vec![Action::Preedit {
            text: String::new(),
            cursor: None,
        }],
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for CodeView<'_, Message>
where
    Renderer: text::Renderer<Font = Font>,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State<Renderer::Paragraph>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::<Renderer::Paragraph> {
            cache: RefCell::new(Cache::new()),
            numbers: RefCell::new(Cache::new()),
            highlighter: RefCell::new(Highlighter::new(Syntax::Plain)),
            want_cols: Cell::new(None),
            column: Cell::new(0.0),
            dragging: Cell::new(false),
            modifiers: Cell::new(Modifiers::default()),
            window_focused: Cell::new(true),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(if self.wrap { Length::Fill } else { Length::Shrink }, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        stats::LAYOUTS.fetch_add(1, Relaxed);
        let state = tree.state.downcast_ref::<State<Renderer::Paragraph>>();
        if state.column.get() == 0.0 {
            let probe = <Renderer::Paragraph as Paragraph>::with_text(self.text("0", 1000.0));
            state.column.set(probe.min_width());
        }
        // The size is the visual rows by the line height, and the longest line by the column width,
        // or, when wrapping, the width of the view: the rows themselves come from the editor.
        let doc = self.editor.document();
        let avail = limits.max().width;
        let wrap = self.wrap && avail.is_finite();
        let cols = wrap.then(|| (((avail - self.left(state) - PAD) / state.column.get()).floor().max(1.0)) as usize);
        state.want_cols.set(cols);
        let width = if wrap {
            avail
        } else {
            self.left(state) + PAD + (doc.longest_line_columns() as f32 + 1.0) * state.column.get()
        };
        let height = 2.0 * PAD + self.editor.rows().total() as f32 * self.line_height;
        layout::Node::new(Size::new(width, height))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State<Renderer::Paragraph>>();
        let bounds = layout.bounds();
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => state.modifiers.set(*m),
            Event::Window(window::Event::Focused) => state.window_focused.set(true),
            Event::Window(window::Event::Unfocused) => state.window_focused.set(false),
            Event::InputMethod(event) => {
                for action in ime_actions(event) {
                    shell.publish((self.on_action)(action));
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Window(window::Event::RedrawRequested(_)) => {
                if state.want_cols.get() != self.editor.wrap() {
                    shell.publish((self.on_action)(Action::Wrap(state.want_cols.get())));
                }
                if !state.window_focused.get() {
                    shell.request_input_method::<&str>(&InputMethod::Disabled);
                    return;
                }
                // The input method wants the caret's rectangle in window coordinates, to put its
                // candidate list next to it, and shows the composition itself over the caret.
                let at = self.editor.cursor();
                let vrow = self.editor.cursor_row();
                let x = self
                    .row_refs(vrow..vrow + 1)
                    .first()
                    .and_then(|row| self.x_of(state, row, at.col))
                    .unwrap_or(0.0);
                let caret = Rectangle::new(
                    Point::new(
                        bounds.x + self.left(state) + x,
                        bounds.y + PAD + vrow as f32 * self.line_height,
                    ),
                    Size::new(1.0, self.line_height),
                );
                shell.request_input_method(&InputMethod::Enabled {
                    cursor: caret,
                    purpose: input_method::Purpose::Normal,
                    preedit: self.editor.preedit().map(|p| input_method::Preedit {
                        content: p.text.as_str(),
                        selection: p.cursor.clone(),
                        text_size: Some(self.size),
                    }),
                });
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key, modifiers, text, ..
            }) if self.accepts_keys => {
                let page = ((viewport.height / self.line_height) as isize - 1).max(1);
                let actions = match keys(key, *modifiers, text.as_deref(), page) {
                    Keys::Ignore => return,
                    Keys::Actions(actions) => actions,
                    outcome @ (Keys::Copy | Keys::Cut) => {
                        if let Some(selected) = self.editor.selected_text() {
                            clipboard.write(clipboard::Kind::Standard, selected);
                        }
                        // Backspace on a selection removes it, and does nothing without one.
                        if outcome == Keys::Cut {
                            vec![Action::Backspace]
                        } else {
                            vec![]
                        }
                    }
                    Keys::Paste => match clipboard.read(clipboard::Kind::Standard) {
                        Some(text) => vec![Action::Paste(text)],
                        None => return,
                    },
                };
                for action in actions {
                    shell.publish((self.on_action)(action));
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(point) = cursor.position_over(bounds) {
                    let (at, upstream) = self.position_at(state, bounds, point);
                    state.dragging.set(true);
                    shell.publish((self.on_action)(Action::Click {
                        at,
                        extend: state.modifiers.get().shift(),
                        upstream,
                    }));
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                // The visible part of the editor, not only the rows: a press on the blank area under the
                // text opens the menu too.
                if let (Some(point), Some(on_context)) = (cursor.position_over(*viewport), &self.on_context) {
                    shell.publish(on_context(point));
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging.get() => {
                if let Some(point) = cursor.position() {
                    let (at, _) = self.position_at(state, bounds, point);
                    shell.publish((self.on_action)(Action::Drag(at)));
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => state.dragging.set(false),
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let started = Instant::now();
        let bounds = layout.bounds();
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        let state = tree.state.downcast_ref::<State<Renderer::Paragraph>>();
        let column = state.column.get();
        let doc = self.editor.document();
        let total = self.editor.rows().total();

        let (first, last) = visible_rows(
            visible.y - bounds.y - PAD,
            visible.y + visible.height - bounds.y - PAD,
            self.line_height,
            total,
        );
        let keep = first.saturating_sub(MARGIN)..(last + MARGIN).min(total);
        let refs = self.row_refs(keep.clone());

        let mut cache = state.cache.borrow_mut();
        cache.retain(keep);
        if let (Some(top), Some(bottom)) = (refs.first(), refs.last()) {
            let mut highlighter = state.highlighter.borrow_mut();
            highlighter.set_syntax(self.syntax);
            let colours = highlighter.rows(doc, top.line..bottom.line + 1);
            // The margin rows are created too, so scrolling by a few lines finds them ready.
            for row in &refs {
                let line = doc.line(row.line).unwrap_or("");
                let text = &line[row.range.clone()];
                let spans = colours
                    .get(row.line - top.line)
                    .map_or_else(Vec::new, |c| slice_spans(&c.spans, row.range.clone()));
                cache.get_or_create(row.vrow, row_fingerprint(text, &spans, self.style.key()), || {
                    self.paragraph(text, column, &spans)
                });
            }
        }
        stats::PEAK_LIVE.fetch_max(cache.len(), Relaxed);

        // The rows that are on screen, not the margin.
        let shown: Vec<&RowRef> = refs.iter().filter(|r| (first..last).contains(&r.vrow)).collect();
        // Where, from the left of the text, the character at `byte` of the row starts. The paragraph
        // counts in grapheme clusters, and so does the editor, so a letter with an accent is one step.
        let x_of = |row: &RowRef, byte: usize| -> f32 {
            let (Some(line), Some((_, paragraph))) = (doc.line(row.line), cache.rows.get(&row.vrow)) else {
                return 0.0;
            };
            let byte = byte.clamp(row.range.start, row.range.end);
            let chars = line[row.range.start..byte].graphemes(true).count();
            paragraph.grapheme_position(0, chars).map_or(0.0, |p| p.x)
        };
        let left = self.left(state);
        let origin = |vrow: usize| Point::new(bounds.x + left, bounds.y + PAD + vrow as f32 * self.line_height);

        if let Some((start, end)) = self.editor.selection() {
            for row in shown.iter().filter(|r| (start.line..=end.line).contains(&r.line)) {
                let from = if row.line == start.line { start.col } else { 0 };
                let to = if row.line == end.line { end.col } else { usize::MAX };
                let (from, to) = (
                    from.clamp(row.range.start, row.range.end),
                    to.clamp(row.range.start, row.range.end),
                );
                let x0 = x_of(row, from);
                // a line break inside the selection is drawn as one more column, after its last row
                let x1 = x_of(row, to) + if row.last && row.line < end.line { column } else { 0.0 };
                if x1 > x0 {
                    let top_left = origin(row.vrow);
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: Rectangle::new(
                                Point::new(top_left.x + x0, top_left.y),
                                Size::new(x1 - x0, self.line_height),
                            ),
                            ..renderer::Quad::default()
                        },
                        self.style.selection,
                    );
                }
            }
        }

        for row in &shown {
            if let Some((_, paragraph)) = cache.rows.get(&row.vrow) {
                renderer.fill_paragraph(paragraph, origin(row.vrow), self.style.text, visible);
            }
        }

        let at = self.editor.cursor();
        let cursor_row = self.editor.cursor_row();
        if let Some(row) = shown.iter().find(|r| r.vrow == cursor_row) {
            let top_left = origin(row.vrow);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(
                        Point::new(top_left.x + x_of(row, at.col), top_left.y),
                        Size::new(CURSOR_WIDTH, self.line_height),
                    ),
                    ..renderer::Quad::default()
                },
                self.style.cursor,
            );
        }

        // The gutter goes last and in a layer of its own: within one layer iced draws every quad
        // before any text, so a background quad alone would not hide the text scrolled under it. It
        // stays at the left edge of the view when the text scrolls sideways; its rows scroll with the
        // text, so they cannot drift. Only the first row of a wrapped line carries its number.
        if self.gutter {
            let lines = doc.line_count();
            let gutter = gutter_width(lines, column);
            let number_width = number_width(lines, column);
            let mut numbers = state.numbers.borrow_mut();
            let numbered: Vec<&&RowRef> = shown.iter().filter(|r| r.range.start == 0).collect();
            numbers.retain(match (numbered.first(), numbered.last()) {
                (Some(top), Some(bottom)) => top.line..bottom.line + 1,
                _ => 0..0,
            });
            let strip = Rectangle::new(Point::new(visible.x, visible.y), Size::new(gutter, visible.height));
            renderer.with_layer(strip, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: strip,
                        ..renderer::Quad::default()
                    },
                    self.style.gutter_background,
                );
                for row in numbered {
                    let label = (row.line + 1).to_string();
                    let paragraph = numbers.get_or_create(row.line, number_width.to_bits() as u64, || {
                        <Renderer::Paragraph as Paragraph>::with_text(self.text(&label, number_width))
                    });
                    let x = flush_right(visible.x + GUTTER_PAD, number_width, paragraph.min_width());
                    let top = bounds.y + PAD + row.vrow as f32 * self.line_height;
                    renderer.fill_paragraph(paragraph, Point::new(x, top), self.style.gutter_text, strip);
                }
            });
        }

        let ns = started.elapsed().as_nanos() as u64;
        stats::DRAWS.fetch_add(1, Relaxed);
        stats::DRAW_NS.fetch_add(ns, Relaxed);
        stats::DRAW_NS_MAX.fetch_max(ns, Relaxed);
    }
}

impl<'a, Message, Theme, Renderer> From<CodeView<'a, Message>> for Element<'a, Message, Theme, Renderer>
where
    Renderer: text::Renderer<Font = Font> + 'a,
    Message: 'a,
    Theme: 'a,
{
    fn from(view: CodeView<'a, Message>) -> Self {
        Element::new(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_are_cut_to_the_row_and_move_with_it() {
        let spans = [(0..3, Kind::Key), (6..14, Kind::String), (20..24, Kind::Number)];
        // the row shows bytes 5..15 of the line
        assert_eq!(slice_spans(&spans, 5..15), vec![(1..9, Kind::String)]);
        assert_eq!(slice_spans(&spans, 0..8), vec![(0..3, Kind::Key), (6..8, Kind::String)]);
        assert_eq!(slice_spans(&spans, 14..20), vec![]);
        assert_eq!(slice_spans(&spans, 0..30).len(), 3);
    }

    #[test]
    fn a_line_without_spans_is_one_plain_piece() {
        assert_eq!(pieces("abc", &[]), vec![(0..3, None)]);
        assert_eq!(pieces("", &[]), vec![]);
    }

    #[test]
    fn spans_split_the_line_and_the_gaps_stay_plain() {
        let spans = [(2..5, Kind::String), (7..9, Kind::Number)];
        assert_eq!(
            pieces("a=\"xy\" #12", &spans),
            vec![
                (0..2, None),
                (2..5, Some(Kind::String)),
                (5..7, None),
                (7..9, Some(Kind::Number)),
                (9..10, None),
            ]
        );
    }

    #[test]
    fn the_pieces_always_cover_the_whole_line_without_overlap() {
        let line = "k = \"ñandú\" # 日本";
        let spans = [
            (0..1, Kind::Key),
            (4..12, Kind::String),
            (13..line.len(), Kind::Comment),
        ];
        let all = pieces(line, &spans);
        assert_eq!(all.first().unwrap().0.start, 0);
        assert_eq!(all.last().unwrap().0.end, line.len());
        assert!(all.windows(2).all(|w| w[0].0.end == w[1].0.start));
        assert!(
            all.iter()
                .all(|(r, _)| line.is_char_boundary(r.start) && line.is_char_boundary(r.end))
        );
    }

    #[test]
    fn a_span_that_runs_past_the_line_or_off_a_boundary_is_cut_back() {
        let line = "añ";
        // 2 is inside the two-byte ñ, 99 is past the end
        let all = pieces(line, &[(0..2, Kind::Key), (3..99, Kind::String)]);
        assert!(
            all.iter()
                .all(|(r, _)| line.is_char_boundary(r.start) && line.is_char_boundary(r.end))
        );
        assert_eq!(all.last().unwrap().0.end, line.len());
    }

    #[test]
    fn digits_of_a_line_count() {
        for (n, d) in [
            (0, 1),
            (1, 1),
            (9, 1),
            (10, 2),
            (99, 2),
            (100, 3),
            (99_999, 5),
            (100_000, 6),
        ] {
            assert_eq!(digits(n), d, "{n}");
        }
    }

    #[test]
    fn the_gutter_has_room_for_three_digits_and_grows_with_the_line_count() {
        let (column, edge) = (10.0, 2.0 * GUTTER_PAD);
        assert_eq!(
            gutter_width(5, column),
            3.0 * column + edge,
            "short files do not jump at 10 and 100"
        );
        assert_eq!(gutter_width(999, column), 3.0 * column + edge);
        assert_eq!(gutter_width(1_000, column), 4.0 * column + edge);
        assert_eq!(gutter_width(50_000, column), 5.0 * column + edge);
    }

    #[test]
    fn a_number_is_flush_with_the_right_end_of_its_area() {
        assert_eq!(flush_right(8.0, 40.0, 10.0), 38.0);
        assert_eq!(flush_right(8.0, 40.0, 40.0), 8.0);
        assert_eq!(flush_right(8.0, 40.0, 50.0), 8.0, "never to the left of the area");
    }

    #[test]
    fn the_number_text_ends_at_the_gutter_edge() {
        // the number area is the gutter without its two margins
        assert_eq!(number_width(1_000, 10.0), 40.0);
    }

    #[test]
    fn the_visible_rows_are_the_ones_the_span_touches() {
        // 20 px rows, a 100 px window starting at the top: rows 0..5.
        assert_eq!(visible_rows(0.0, 100.0, 20.0, 1000), (0, 5));
        // Starting mid-row 3 (y = 70) shows part of row 3 through row 7.
        assert_eq!(visible_rows(70.0, 170.0, 20.0, 1000), (3, 9));
    }

    #[test]
    fn the_visible_rows_never_go_past_the_document() {
        assert_eq!(visible_rows(0.0, 10_000.0, 20.0, 12), (0, 12));
        assert_eq!(visible_rows(5_000.0, 5_100.0, 20.0, 12), (12, 12));
        assert_eq!(visible_rows(-30.0, 40.0, 20.0, 12), (0, 2));
    }

    #[test]
    fn retain_drops_the_rows_outside_the_range() {
        let mut cache = Cache::new();
        for i in 0..10 {
            cache.get_or_create(i, 0, || i);
        }
        cache.retain(3..6);
        assert_eq!(cache.len(), 3);
        assert!(cache.rows.contains_key(&3) && !cache.rows.contains_key(&6));
    }

    #[test]
    fn a_row_whose_text_changed_is_built_again_and_one_that_did_not_is_kept() {
        let mut cache = Cache::new();
        cache.get_or_create(0, fingerprint("a"), || "first");
        assert_eq!(*cache.get_or_create(0, fingerprint("a"), || "again"), "first");
        assert_eq!(*cache.get_or_create(0, fingerprint("b"), || "again"), "again");
    }

    fn press(key: Key, modifiers: Modifiers, text: Option<&str>) -> Keys {
        keys(&key, modifiers, text, 10)
    }

    fn named(n: Named) -> Key {
        Key::Named(n)
    }

    fn mv(motion: Motion, select: bool) -> Keys {
        Keys::Actions(vec![Action::Move { motion, select }])
    }

    #[test]
    fn arrows_move_and_shift_selects() {
        assert_eq!(
            press(named(Named::ArrowLeft), Modifiers::empty(), None),
            mv(Motion::Left, false)
        );
        assert_eq!(
            press(named(Named::ArrowDown), Modifiers::SHIFT, None),
            mv(Motion::Down, true)
        );
    }

    #[test]
    fn control_turns_arrows_and_home_end_into_word_and_document_moves() {
        let ctrl = Modifiers::CTRL;
        assert_eq!(
            press(named(Named::ArrowRight), ctrl, None),
            mv(Motion::WordRight, false)
        );
        assert_eq!(press(named(Named::Home), ctrl, None), mv(Motion::DocStart, false));
        assert_eq!(
            press(named(Named::End), ctrl | Modifiers::SHIFT, None),
            mv(Motion::DocEnd, true)
        );
        assert_eq!(
            press(named(Named::End), Modifiers::empty(), None),
            mv(Motion::LineEnd, false)
        );
    }

    #[test]
    fn page_keys_move_by_the_page_size() {
        assert_eq!(
            press(named(Named::PageDown), Modifiers::empty(), None),
            mv(Motion::Lines(10), false)
        );
        assert_eq!(
            press(named(Named::PageUp), Modifiers::empty(), None),
            mv(Motion::Lines(-10), false)
        );
    }

    #[test]
    fn deleting_keys() {
        assert_eq!(
            press(named(Named::Backspace), Modifiers::empty(), None),
            Keys::Actions(vec![Action::Backspace])
        );
        assert_eq!(
            press(named(Named::Delete), Modifiers::CTRL, None),
            Keys::Actions(vec![Action::DeleteWord])
        );
    }

    #[test]
    fn tab_inserts_four_spaces() {
        assert_eq!(
            press(named(Named::Tab), Modifiers::empty(), Some("\t")),
            Keys::Actions(vec![Action::Insert(' '); 4])
        );
    }

    #[test]
    fn ctrl_tab_and_shift_tab_are_left_to_the_application() {
        let press = |m| keys(&Key::Named(Named::Tab), m, Some("\t"), 10);
        assert_eq!(press(Modifiers::CTRL), Keys::Ignore);
        assert_eq!(press(Modifiers::SHIFT), Keys::Ignore);
    }

    #[test]
    fn typed_text_is_inserted_and_control_characters_are_not() {
        assert_eq!(
            press(Key::Character("ñ".into()), Modifiers::empty(), Some("ñ")),
            Keys::Actions(vec![Action::Insert('ñ')])
        );
        assert_eq!(
            press(Key::Character("a".into()), Modifiers::empty(), Some("\u{7f}")),
            Keys::Ignore
        );
    }

    #[test]
    fn a_numpad_key_types_its_digit_when_num_lock_is_on() {
        // With Num Lock on, the numpad's keys arrive under their navigation names, with the digit as the text.
        let type_ = |c: char| Keys::Actions(vec![Action::Insert(c)]);
        assert_eq!(press(named(Named::End), Modifiers::empty(), Some("1")), type_('1'));
        assert_eq!(
            press(named(Named::ArrowDown), Modifiers::empty(), Some("2")),
            type_('2')
        );
        assert_eq!(press(named(Named::Delete), Modifiers::empty(), Some(".")), type_('.'));
        assert_eq!(press(named(Named::Insert), Modifiers::empty(), Some("0")), type_('0'));
    }

    #[test]
    fn a_numpad_key_navigates_when_num_lock_is_off() {
        assert_eq!(
            press(named(Named::End), Modifiers::empty(), None),
            mv(Motion::LineEnd, false)
        );
        assert_eq!(
            press(named(Named::Delete), Modifiers::empty(), None),
            Keys::Actions(vec![Action::Delete])
        );
    }

    #[test]
    fn a_shortcut_with_text_is_still_a_shortcut() {
        assert_eq!(
            press(named(Named::End), Modifiers::CTRL, Some("1")),
            mv(Motion::DocEnd, false)
        );
    }

    #[test]
    fn control_shortcuts() {
        let ctrl = Modifiers::CTRL;
        assert_eq!(
            press(Key::Character("a".into()), ctrl, Some("a")),
            Keys::Actions(vec![Action::SelectAll])
        );
        assert_eq!(press(Key::Character("c".into()), ctrl, Some("c")), Keys::Copy);
        assert_eq!(press(Key::Character("x".into()), ctrl, Some("x")), Keys::Cut);
        assert_eq!(press(Key::Character("v".into()), ctrl, Some("v")), Keys::Paste);
        assert_eq!(press(Key::Character("q".into()), ctrl, Some("q")), Keys::Ignore);
    }

    #[test]
    fn undo_and_redo_shortcuts() {
        let z = || Key::Character("z".into());
        assert_eq!(
            press(z(), Modifiers::CTRL, Some("z")),
            Keys::Actions(vec![Action::Undo])
        );
        assert_eq!(
            press(z(), Modifiers::CTRL | Modifiers::SHIFT, Some("Z")),
            Keys::Actions(vec![Action::Redo])
        );
        assert_eq!(
            press(Key::Character("y".into()), Modifiers::CTRL, Some("y")),
            Keys::Actions(vec![Action::Redo])
        );
    }

    #[test]
    fn input_method_events_become_editor_actions() {
        use input_method::Event;
        assert_eq!(ime_actions(&Event::Opened), vec![]);
        assert_eq!(
            ime_actions(&Event::Preedit("にほ".into(), Some(0..3))),
            vec![Action::Preedit {
                text: "にほ".into(),
                cursor: Some(0..3)
            }]
        );
        assert_eq!(
            ime_actions(&Event::Commit("日本".into())),
            vec![Action::Commit("日本".into())]
        );
    }

    #[test]
    fn closing_the_input_method_cancels_the_composition() {
        assert_eq!(
            ime_actions(&input_method::Event::Closed),
            vec![Action::Preedit {
                text: String::new(),
                cursor: None
            }]
        );
    }

    #[test]
    fn a_character_with_alt_held_is_not_typed() {
        assert_eq!(
            press(Key::Character("q".into()), Modifiers::ALT, Some("q")),
            Keys::Ignore
        );
    }

    #[test]
    fn a_row_is_built_again_when_the_colours_change() {
        let spans = [(0..1, Kind::Key)];
        let dark = Style {
            text: Color::BLACK,
            cursor: Color::BLACK,
            selection: Color::BLACK,
            gutter_text: Color::BLACK,
            gutter_background: Color::BLACK,
            kinds: [Color::WHITE; 6],
        };
        let light = Style {
            kinds: [Color::BLACK; 6],
            ..dark
        };
        assert_ne!(
            row_fingerprint("a", &spans, dark.key()),
            row_fingerprint("a", &spans, light.key())
        );
        assert_eq!(
            row_fingerprint("a", &spans, dark.key()),
            row_fingerprint("a", &spans, dark.key())
        );
        assert_eq!(dark.color(Kind::Punct), Color::WHITE);
    }

    #[test]
    fn without_a_gutter_the_text_starts_at_the_margin() {
        assert_eq!(text_left(false, 50_000, 8.0), PAD);
        assert_eq!(text_left(true, 50_000, 8.0), gutter_width(50_000, 8.0) + PAD);
    }
}
