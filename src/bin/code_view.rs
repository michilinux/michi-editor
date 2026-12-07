//! Experiment: opens a file in the `CodeView` prototype.
//!   code_view <file>                  look at it
//!   code_view <file> --bench [lines]  scroll it end to end by `lines` per frame (default 100), print
//!                                     memory at each stage and exit
#[path = "../ui/code_view/mod.rs"]
mod code_view;

use std::time::{Duration, Instant};

use code_view::{CodeView, Document, stats};
use iced::widget::{Id, column, scrollable, text};
use iced::{Element, Font, Length, Subscription, Task, window};
use std::sync::atomic::Ordering::Relaxed;

const SIZE: f32 = 14.0;
const LINE_HEIGHT: f32 = 20.0;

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
        "{label:<34} RSS={:>7} kB  Anon={:>7} kB  PSS={:>7} kB  created={:>7}  peak_live={:>4}",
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

struct App {
    document: Document,
    started: Instant,
    bench: Option<Bench>,
}

fn id() -> Id {
    Id::new("code-view")
}

impl App {
    fn view(&self) -> Element<'_, Message> {
        let view = CodeView::new(&self.document, Font::with_name("Noto Sans Mono"), SIZE, LINE_HEIGHT);
        column![
            scrollable(view)
                .id(id())
                .direction(scrollable::Direction::Both {
                    vertical: scrollable::Scrollbar::new(),
                    horizontal: scrollable::Scrollbar::new()
                })
                .width(Length::Fill)
                .height(Length::Fill),
            text(format!("{} líneas", self.document.line_count())).size(12),
        ]
        .into()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let Message::Frame(now) = message;
        let height = self.document.line_count() as f32 * LINE_HEIGHT;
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

    fn subscription(&self) -> Subscription<Message> {
        if self.bench.is_some() {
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
        .expect("usage: code_view <file> [--bench [lines per frame]]")
        .clone();
    let started = Instant::now();
    let document = Document::load(std::path::Path::new(&path)).expect("cannot read the file");
    println!("apertura (lectura + partido en líneas): {:?}", started.elapsed());
    mem("1 abierto (antes del primer render)");
    let make_bench = move || {
        args.iter().any(|a| a == "--bench").then(|| Bench {
            lines_per_frame: args
                .iter()
                .position(|a| a == "--bench")
                .and_then(|i| args.get(i + 1)?.parse().ok())
                .unwrap_or(100.0),
            phase: Phase::Settle,
            y: 0.0,
            sweeps_done: 0,
            last_frame: None,
            dts: Vec::new(),
            sweep_started: Instant::now(),
        })
    };
    iced::application(
        move || {
            (
                App {
                    document: document.clone(),
                    started: Instant::now(),
                    bench: make_bench(),
                },
                Task::none(),
            )
        },
        App::update,
        App::view,
    )
    .subscription(App::subscription)
    .window_size((960.0, 640.0))
    .run()
}
