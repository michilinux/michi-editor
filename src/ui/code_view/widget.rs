//! Draws a `Document` one `Paragraph` per logical line, creating only the ones near the viewport.
//!
//! The widget is as tall and as wide as the whole document and sits inside iced's `scrollable`, which
//! keeps owning scrolling. What makes it cheap is `draw`: it receives the visible part of itself
//! (`viewport`) and asks the renderer for those rows only. `text_editor` instead hands the whole text
//! to cosmic-text, which shapes and lays out every line.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::text::{self, Paragraph, Text};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Widget, mouse};
use iced::widget::text::{Shaping, Wrapping};
use iced::{Element, Font, Length, Pixels, Point, Rectangle, Size, alignment};

use super::document::Document;

/// Rows kept ready above and below the visible ones.
pub const MARGIN: usize = 20;
/// Left and top padding of the text.
pub const PAD: f32 = 12.0;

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

/// The paragraphs of the rows near the viewport, by line index. It holds at most the visible rows
/// plus `MARGIN` on each side because `retain` runs on every draw and drops the rest, which drops
/// each `Paragraph` and its cosmic-text buffer with it.
///
/// Keyed by line index for now. An edit that inserts or removes a line shifts every index after it,
/// so editing will call `invalidate_from(first_changed_line)` (below), which is why the cache is
/// behind a method and not a bare map.
struct Cache<P> {
    rows: HashMap<usize, P>,
}

impl<P> Cache<P> {
    fn new() -> Self {
        Cache { rows: HashMap::new() }
    }

    fn retain(&mut self, keep: Range<usize>) {
        self.rows.retain(|i, _| keep.contains(i));
    }

    fn get_or_create(&mut self, index: usize, create: impl FnOnce() -> P) -> &P {
        self.rows.entry(index).or_insert_with(|| {
            stats::CREATED.fetch_add(1, Relaxed);
            create()
        })
    }

    /// Forgets every row from `first` on, which is what a line insertion or removal at `first` needs.
    #[allow(dead_code)]
    fn invalidate_from(&mut self, first: usize) {
        self.rows.retain(|i, _| *i < first);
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
    /// Width of one column of the monospace font, measured once.
    column: Cell<f32>,
}

pub struct CodeView<'a> {
    document: &'a Document,
    font: Font,
    size: Pixels,
    line_height: f32,
}

impl<'a> CodeView<'a> {
    pub fn new(document: &'a Document, font: Font, size: impl Into<Pixels>, line_height: f32) -> Self {
        CodeView {
            document,
            font,
            size: size.into(),
            line_height,
        }
    }

    fn text<'t>(&self, content: &'t str, width: f32) -> Text<&'t str, Font> {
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
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for CodeView<'_>
where
    Renderer: text::Renderer<Font = Font>,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State<Renderer::Paragraph>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::<Renderer::Paragraph> {
            cache: RefCell::new(Cache::new()),
            column: Cell::new(0.0),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, _limits: &layout::Limits) -> layout::Node {
        stats::LAYOUTS.fetch_add(1, Relaxed);
        let state = tree.state.downcast_ref::<State<Renderer::Paragraph>>();
        if state.column.get() == 0.0 {
            let probe = <Renderer::Paragraph as Paragraph>::with_text(self.text("0", 1000.0));
            state.column.set(probe.min_width());
        }
        // Logical lines and visual rows are the same thing in this prototype (no wrapping), so the
        // size is lines x line height by longest line x column width.
        let rows = self.document.line_count();
        let width = 2.0 * PAD + (self.document.longest_line_chars() as f32 + 1.0) * state.column.get();
        let height = 2.0 * PAD + rows as f32 * self.line_height;
        layout::Node::new(Size::new(width, height))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        style: &renderer::Style,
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
        let rows = self.document.line_count();

        let (first, last) = visible_rows(
            visible.y - bounds.y - PAD,
            visible.y + visible.height - bounds.y - PAD,
            self.line_height,
            rows,
        );
        let keep = first.saturating_sub(MARGIN)..(last + MARGIN).min(rows);

        let mut cache = state.cache.borrow_mut();
        cache.retain(keep.clone());
        // The margin rows are created too, so scrolling by a few lines finds them ready.
        for index in keep.clone() {
            let Some(line) = self.document.line(index) else { break };
            let width = (line.chars().count() as f32 + 1.0) * column;
            cache.get_or_create(index, || {
                <Renderer::Paragraph as Paragraph>::with_text(self.text(line, width))
            });
        }
        stats::PEAK_LIVE.fetch_max(cache.len(), Relaxed);

        for index in first..last {
            if let Some(paragraph) = cache.rows.get(&index) {
                let position = Point::new(bounds.x + PAD, bounds.y + PAD + index as f32 * self.line_height);
                renderer.fill_paragraph(paragraph, position, style.text_color, visible);
            }
        }

        let ns = started.elapsed().as_nanos() as u64;
        stats::DRAWS.fetch_add(1, Relaxed);
        stats::DRAW_NS.fetch_add(ns, Relaxed);
        stats::DRAW_NS_MAX.fetch_max(ns, Relaxed);
    }
}

impl<'a, Message, Theme, Renderer> From<CodeView<'a>> for Element<'a, Message, Theme, Renderer>
where
    Renderer: text::Renderer<Font = Font> + 'a,
    Message: 'a,
    Theme: 'a,
{
    fn from(view: CodeView<'a>) -> Self {
        Element::new(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            cache.get_or_create(i, || i);
        }
        cache.retain(3..6);
        assert_eq!(cache.len(), 3);
        assert!(cache.rows.contains_key(&3) && !cache.rows.contains_key(&6));
    }

    #[test]
    fn invalidating_from_a_line_keeps_only_the_rows_before_it() {
        let mut cache = Cache::new();
        for i in 0..10 {
            cache.get_or_create(i, || i);
        }
        cache.invalidate_from(4);
        assert_eq!(cache.len(), 4);
        assert!(cache.rows.contains_key(&3) && !cache.rows.contains_key(&4));
    }
}
