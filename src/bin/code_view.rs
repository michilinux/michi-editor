//! Experiment: opens a file in the `CodeView` prototype.
//!   code_view <file>                       edit it
//!   code_view <file> --bench [lines]       scroll it end to end by `lines` per frame (default 100)
//!   code_view <file> --bench-edit          type, split lines, select, delete and paste in bulk
//! Both benchmarks print memory at each stage and exit.
#[path = "../ui/code_view/mod.rs"]
mod code_view;
// the tokenizer the real editor already uses; the prototype needs only `tokens`
#[allow(dead_code)]
#[path = "../syntax.rs"]
mod syntax;

use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use code_view::widget::PAD;
use code_view::widget::stats;
use code_view::{Action, CodeView, Document, Editor, Motion, Position, Style, text_left};
use unicode_segmentation::UnicodeSegmentation;

use iced::widget::{Id, column, scrollable, text};
use iced::{Color, Element, Font, Length, Size, Subscription, Task, Theme, window};

const SIZE: f32 = 14.0;
const LINE_HEIGHT: f32 = 20.0;
/// Noto Sans Mono advances 0.6 em; the widget measures the real value, this only places the scroll.
const COLUMN: f32 = SIZE * 0.6;

fn mem(label: &str) {
    let get = |p: &str, k: &str| -> u64 {
        std::fs::read_to_string(p)
            .unwrap()
            .lines()
            .find(|l| l.starts_with(k))
            .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
            .unwrap_or(0)
    };
    println!(
        "{label:<44} RSS={:>7} kB  Anon={:>7} kB  PSS={:>7} kB  created={:>7}  peak_live={:>4}",
        get("/proc/self/status", "VmRSS"),
        get("/proc/self/status", "RssAnon"),
        get("/proc/self/smaps_rollup", "Pss:"),
        stats::CREATED.load(Relaxed),
        stats::PEAK_LIVE.load(Relaxed),
    );
}

#[derive(Debug, Clone)]
enum Message {
    Frame(Instant),
    Action(Action),
    Scrolled(scrollable::Viewport),
}

#[derive(PartialEq, Clone, Copy)]
enum Phase {
    Settle,
    Down,
    Up,
}

struct Bench {
    lines_per_frame: f32,
    phase: Phase,
    y: f32,
    sweeps_done: u32,
    last_frame: Option<Instant>,
    dts: Vec<f32>,
    sweep_started: Instant,
}

/// Bulk edits, one stage at a time, with the memory read after the next frame has drawn them.
struct EditBench {
    stage: usize,
    tick: u32,
    settled: bool,
    whole_text: String,
    original: String,
    final_text: String,
    steps: usize,
    started: Instant,
    slowest_action: Duration,
}

struct App {
    editor: Editor,
    syntax: syntax::Syntax,
    wrap: bool,
    started: Instant,
    bench: Option<Bench>,
    edit_bench: Option<EditBench>,
    /// Size and offset of the scrollable, as last seen or last asked for.
    view: Size,
    offset: scrollable::AbsoluteOffset,
}

fn apply(editor: &mut Editor, slowest: &mut Duration, actions: &mut dyn Iterator<Item = Action>) {
    for action in actions {
        let t = Instant::now();
        editor.perform(action);
        *slowest = (*slowest).max(t.elapsed());
    }
}

fn id() -> Id {
    Id::new("code-view")
}

/// Carbonfox dark, as the real editor's `Palette::kind_color` maps it, in the order of `Kind`.
fn kinds() -> [Color; 6] {
    let (dim, string, number, key, heading) = (
        Color::from_rgb8(0xDF, 0xDF, 0xE0),
        Color::from_rgb8(0x25, 0xBE, 0x6A),
        Color::from_rgb8(0x78, 0xA9, 0xFF),
        Color::from_rgb8(0xFF, 0x9F, 0x43),
        Color::from_rgb8(0x3D, 0xDB, 0xD9),
    );
    [dim, string, number, key, heading, dim]
}

impl App {
    fn theme(&self) -> Theme {
        Theme::Dark
    }

    fn view(&self) -> Element<'_, Message> {
        let style = Style {
            text: Color::from_rgb8(0xF2, 0xF4, 0xF8),
            cursor: Color::from_rgb8(0xFF, 0x9F, 0x43),
            selection: Color::from_rgb8(0x52, 0x52, 0x53),
            gutter_text: Color::from_rgb8(0x52, 0x52, 0x53),
            gutter_background: Color::from_rgb8(0x28, 0x28, 0x28),
            kinds: kinds(),
        };
        let view = CodeView::new(
            &self.editor,
            Font::with_name("Noto Sans Mono"),
            SIZE,
            LINE_HEIGHT,
            style,
            Message::Action,
        )
        .syntax(self.syntax)
        .wrap(self.wrap);
        let cursor = self.editor.cursor();
        column![
            scrollable(view)
                .id(id())
                .on_scroll(Message::Scrolled)
                .direction(if self.wrap {
                    // embedded: the bar takes its own strip instead of floating over the end of the rows
                    scrollable::Direction::Vertical(scrollable::Scrollbar::new().spacing(4))
                } else {
                    scrollable::Direction::Both {
                        vertical: scrollable::Scrollbar::new(),
                        horizontal: scrollable::Scrollbar::new(),
                    }
                })
                .width(Length::Fill)
                .height(Length::Fill),
            text(format!(
                "{} líneas   Ln {}, Col {}",
                self.editor.document().line_count(),
                cursor.line + 1,
                self.editor
                    .document()
                    .line(cursor.line)
                    .map_or(0, |l| l[..cursor.col].graphemes(true).count())
                    + 1
            ))
            .size(12),
        ]
        .into()
    }

    /// Scrolls just enough to bring the cursor into view.
    fn follow(&mut self) -> Task<Message> {
        let at = self.editor.cursor();
        let chars = self
            .editor
            .document()
            .line(at.line)
            .map_or(0, |l| l[..at.col].graphemes(true).count());
        let left = text_left(true, self.editor.document().line_count(), COLUMN);
        let (x, y) = (
            left + chars as f32 * COLUMN,
            PAD + self.editor.cursor_row() as f32 * LINE_HEIGHT,
        );
        let mut offset = self.offset;
        if y < offset.y {
            offset.y = y - PAD;
        } else if y + LINE_HEIGHT + PAD > offset.y + self.view.height {
            offset.y = y + LINE_HEIGHT + PAD - self.view.height;
        }
        // wrapped text never scrolls sideways; otherwise keep the cursor out from under the gutter
        if self.wrap {
            offset.x = 0.0;
        } else if x - left < offset.x {
            offset.x = (x - left).max(0.0);
        } else if x + COLUMN + PAD > offset.x + self.view.width {
            offset.x = x + COLUMN + PAD - self.view.width;
        }
        offset.y = offset.y.max(0.0);
        if offset == self.offset {
            return Task::none();
        }
        self.offset = offset;
        iced::widget::operation::scroll_to(id(), offset)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Action(action) => {
                self.editor.perform(action);
                self.follow()
            }
            Message::Scrolled(viewport) => {
                self.offset = viewport.absolute_offset();
                self.view = viewport.bounds().size();
                Task::none()
            }
            Message::Frame(now) => {
                if self.edit_bench.is_some() {
                    return self.edit_frame();
                }
                self.sweep_frame(now)
            }
        }
    }

    fn sweep_frame(&mut self, now: Instant) -> Task<Message> {
        let height = self.editor.document().line_count() as f32 * LINE_HEIGHT;
        let Some(bench) = &mut self.bench else {
            return Task::none();
        };
        if let Some(last) = bench.last_frame.replace(now)
            && bench.phase != Phase::Settle
        {
            bench.dts.push(now.duration_since(last).as_secs_f32() * 1000.0);
        }
        match bench.phase {
            Phase::Settle => {
                if self.started.elapsed() >= Duration::from_secs(5) {
                    mem("2 primer render + 5 s");
                    bench.phase = Phase::Down;
                    bench.sweep_started = Instant::now();
                }
                Task::none()
            }
            Phase::Down | Phase::Up => {
                let step = bench.lines_per_frame * LINE_HEIGHT;
                let down = bench.phase == Phase::Down;
                bench.y = if down {
                    bench.y + step
                } else {
                    (bench.y - step).max(0.0)
                };
                let finished = if down { bench.y >= height } else { bench.y <= 0.0 };
                if finished {
                    let secs = bench.sweep_started.elapsed().as_secs_f32();
                    bench.sweeps_done += 1;
                    let label = match bench.sweeps_done {
                        1 => "3 tras recorrer hasta el final".to_string(),
                        2 => "4 tras volver al inicio".to_string(),
                        n if n % 2 == 1 => format!("5 vuelta {} ida (final)", (n - 1) / 2),
                        n => format!("5 vuelta {} regreso (inicio)", (n - 2) / 2),
                    };
                    mem(&label);
                    println!("   barrido {} en {secs:.2} s", bench.sweeps_done);
                    if bench.sweeps_done >= 8 {
                        let draws = stats::DRAWS.load(Relaxed).max(1);
                        let mut dts = std::mem::take(&mut bench.dts);
                        dts.sort_by(|a, b| a.partial_cmp(b).unwrap());
                        let pct = |p: f32| dts[((dts.len() - 1) as f32 * p) as usize];
                        println!(
                            "draw: {} llamadas, media {:.0} us, max {:.0} us | layouts del widget: {}",
                            draws,
                            stats::DRAW_NS.load(Relaxed) as f64 / draws as f64 / 1000.0,
                            stats::DRAW_NS_MAX.load(Relaxed) as f64 / 1000.0,
                            stats::LAYOUTS.load(Relaxed),
                        );
                        println!(
                            "intervalo entre fotogramas durante el scroll: mediana {:.1} ms, p99 {:.1} ms, max {:.1} ms, >33 ms: {} de {}",
                            pct(0.5),
                            pct(0.99),
                            dts.last().unwrap(),
                            dts.iter().filter(|d| **d > 33.0).count(),
                            dts.len()
                        );
                        return iced::exit();
                    }
                    bench.phase = if down { Phase::Up } else { Phase::Down };
                    bench.sweep_started = Instant::now();
                }
                iced::widget::operation::scroll_to(id(), scrollable::AbsoluteOffset { x: 0.0, y: bench.y })
            }
        }
    }

    fn edit_frame(&mut self) -> Task<Message> {
        let middle = self.editor.document().line_count() / 2;
        let bench = self.edit_bench.as_mut().expect("checked by the caller");
        let editor = &mut self.editor;
        let mut slowest = bench.slowest_action;
        if !bench.settled {
            if self.started.elapsed() >= Duration::from_secs(5) {
                mem("2 primer render + 5 s");
                bench.settled = true;
                bench.started = Instant::now();
            }
            return Task::none();
        }
        // Each stage runs for some frames, then one more frame draws the result before it is measured.
        let (frames, label): (u32, &str) = match bench.stage {
            0 => (20, "E1 tras escribir 2000 caracteres"),
            1 => (20, "E2 tras 1000 saltos de línea"),
            2 => (1, "E3 con 5000 líneas seleccionadas"),
            3 => (1, "E4 tras copiar la selección"),
            4 => (1, "E5 tras borrar la selección"),
            5 => (1, "E6 tras seleccionar todo y copiar"),
            6 => (1, "E7 tras pegar el documento entero"),
            7 => (1, "E8 tras borrar todo (documento vacío)"),
            8 => (1, "E9 tras pegar de nuevo el documento"),
            9 => (1, "E10 tras deshacer todo"),
            _ => (1, "E11 tras rehacer todo"),
        };
        if bench.tick == 0 {
            match bench.stage {
                0 => {
                    bench.whole_text = editor.document().text();
                    bench.original = bench.whole_text.clone();
                    apply(
                        editor,
                        &mut slowest,
                        &mut std::iter::once(Action::Click {
                            at: Position::new(middle, 0),
                            extend: false,
                            upstream: false,
                        }),
                    );
                }
                2 => apply(
                    editor,
                    &mut slowest,
                    &mut std::iter::once(Action::Move {
                        motion: Motion::Lines(5000),
                        select: true,
                    }),
                ),
                3 => {
                    let t = Instant::now();
                    let copied = editor.selected_text().map_or(0, |s| s.len());
                    println!("   copiar la selección ({copied} bytes): {:?}", t.elapsed());
                }
                4 => apply(editor, &mut slowest, &mut std::iter::once(Action::Backspace)),
                5 => {
                    apply(editor, &mut slowest, &mut std::iter::once(Action::SelectAll));
                    let t = Instant::now();
                    let copied = editor.selected_text().map_or(0, |s| s.len());
                    println!("   copiar todo ({copied} bytes): {:?}", t.elapsed());
                }
                6 => {
                    let text = std::mem::take(&mut bench.whole_text);
                    let t = Instant::now();
                    apply(editor, &mut slowest, &mut std::iter::once(Action::Paste(text.clone())));
                    println!("   pegar todo el documento: {:?}", t.elapsed());
                    bench.whole_text = text;
                }
                7 => apply(
                    editor,
                    &mut slowest,
                    &mut [Action::SelectAll, Action::Backspace].into_iter(),
                ),
                1 => {}
                9 => {
                    bench.final_text = editor.document().text();
                    let (steps, bytes) = (editor.undo_steps(), editor.history_bytes());
                    bench.steps = steps;
                    let (mut slowest_undo, t) = (Duration::ZERO, Instant::now());
                    while editor.undo_steps() > 0 {
                        let step = Instant::now();
                        editor.perform(Action::Undo);
                        slowest_undo = slowest_undo.max(step.elapsed());
                    }
                    println!(
                        "   deshacer {steps} pasos (historial: {} KiB): {:?}, el más lento {:?}",
                        bytes / 1024,
                        t.elapsed(),
                        slowest_undo
                    );
                    println!(
                        "   el texto vuelve al original: {}",
                        editor.document().text() == bench.original
                    );
                }
                10 => {
                    let (mut slowest_redo, t) = (Duration::ZERO, Instant::now());
                    for _ in 0..bench.steps {
                        let step = Instant::now();
                        editor.perform(Action::Redo);
                        slowest_redo = slowest_redo.max(step.elapsed());
                    }
                    println!(
                        "   rehacer {} pasos: {:?}, el más lento {:?}",
                        bench.steps,
                        t.elapsed(),
                        slowest_redo
                    );
                    println!(
                        "   el texto vuelve al final: {}",
                        editor.document().text() == bench.final_text
                    );
                }
                _ => {
                    let text = bench.whole_text.clone();
                    let t = Instant::now();
                    apply(editor, &mut slowest, &mut std::iter::once(Action::Paste(text)));
                    println!("   pegar todo en un documento vacío: {:?}", t.elapsed());
                }
            }
        }
        match bench.stage {
            0 if bench.tick < frames => apply(editor, &mut slowest, &mut std::iter::repeat_n(Action::Insert('x'), 100)),
            1 if bench.tick < frames => apply(editor, &mut slowest, &mut std::iter::repeat_n(Action::Enter, 50)),
            _ => {}
        }
        bench.slowest_action = slowest;
        bench.tick += 1;
        if bench.tick > frames {
            mem(label);
            bench.stage += 1;
            bench.tick = 0;
            if bench.stage > 10 {
                let draws = stats::DRAWS.load(Relaxed).max(1);
                println!(
                    "acción más lenta: {:?} | draw: {} llamadas, media {:.0} us, max {:.0} us",
                    slowest,
                    draws,
                    stats::DRAW_NS.load(Relaxed) as f64 / draws as f64 / 1000.0,
                    stats::DRAW_NS_MAX.load(Relaxed) as f64 / 1000.0,
                );
                return iced::exit();
            }
        }
        self.follow()
    }

    fn subscription(&self) -> Subscription<Message> {
        if self.bench.is_some() || self.edit_bench.is_some() {
            window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        }
    }
}

fn main() -> iced::Result {
    let args: Vec<String> = std::env::args().collect();
    let path = args
        .get(1)
        .expect("usage: code_view <file> [--bench [lines per frame] | --bench-edit]")
        .clone();
    let started = Instant::now();
    let document = Document::load(std::path::Path::new(&path)).expect("cannot read the file");
    println!("apertura (lectura + partido en líneas): {:?}", started.elapsed());
    mem("1 abierto (antes del primer render)");
    let sweeps = args.iter().position(|a| a == "--bench");
    let make_bench = move || {
        sweeps.map(|i| Bench {
            lines_per_frame: args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(100.0),
            phase: Phase::Settle,
            y: 0.0,
            sweeps_done: 0,
            last_frame: None,
            dts: Vec::new(),
            sweep_started: Instant::now(),
        })
    };
    let edit = std::env::args().any(|a| a == "--bench-edit");
    iced::application(
        move || {
            (
                App {
                    editor: Editor::new(document.clone()),
                    syntax: syntax::Syntax::from_path(std::path::Path::new(&path)),
                    wrap: std::env::args().any(|a| a == "--wrap"),
                    started: Instant::now(),
                    bench: make_bench(),
                    edit_bench: edit.then(|| EditBench {
                        stage: 0,
                        tick: 0,
                        settled: false,
                        whole_text: String::new(),
                        original: String::new(),
                        final_text: String::new(),
                        steps: 0,
                        started: Instant::now(),
                        slowest_action: Duration::ZERO,
                    }),
                    view: Size::new(960.0, 600.0),
                    offset: scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                },
                Task::none(),
            )
        },
        App::update,
        App::view,
    )
    .theme(App::theme)
    .subscription(App::subscription)
    .window_size((960.0, 640.0))
    .run()
}
