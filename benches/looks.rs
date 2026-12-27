//! How long the parts that run at every look take.
//!
//! `cargo bench` runs each of them for a moment and prints the millionths of a second one
//! call took (the best of several runs, which is the steadiest number a shared machine
//! gives). It needs nothing but the standard library. The numbers are to be compared on
//! one machine, before and after a change: `cargo bench -- --save before`, change, then
//! `cargo bench -- --against before` prints how each has moved and ends in an error when
//! one is more than a quarter slower.

use std::hint::black_box;
use std::time::{Duration, Instant};

use tusche::present::{Options, Presenter, Rest, TopUp};
use tusche::{
    paint, Canvas, Font, Frame, Ink, Mode, Pace, Panel, Pattern, Profile, Rect, Refused, Style,
    Surface, Target, Update, View,
};

const SIDE: usize = 400;
const TILE: u32 = 20;

/// The picture of `examples/sixty.rs`: a ball, blades, a bar, a clock and running words.
fn scene(c: &mut Canvas, f: &Font, t: f32) {
    c.fill(Ink::White);
    c.rect(Rect::new(0, 0, SIDE as u32, 250), Ink::Dots(232));
    let (span, r) = (SIDE as f32 - 80.0, 34);
    let saw = |v: f32| (v.rem_euclid(2.0) - 1.0).abs();
    let (x, y) = (40.0 + saw(t * 0.83) * span, 44.0 + saw(t * 1.31) * 160.0);
    c.disc(x as i32, y as i32, r, Ink::White);
    c.ring(x as i32, y as i32, r, 6, Ink::Black);
    c.disc(x as i32 - 11, y as i32 - 8, 5, Ink::Black);
    c.disc(x as i32 + 11, y as i32 - 8, 5, Ink::Black);
    let at = |a: f32, d: f32| {
        (
            (110.0 + d * a.cos()).round() as i32,
            (322.0 + d * a.sin()).round() as i32,
        )
    };
    for k in 0..3 {
        let a = t * 4.2 + k as f32 * 2.094;
        c.triangle(
            at(a - 0.26, 14.0),
            at(a + 0.26, 14.0),
            at(a, 62.0),
            Ink::Black,
        );
    }
    c.ring(110, 322, 66, 3, Ink::Black);
    c.stepped(Rect::new(200, 270, 184, 44), 4, Ink::Black, Ink::White);
    c.rect(
        Rect::new(208 + (saw(t * 1.1) * 120.0) as i32, 278, 48, 28),
        Ink::Dots(90),
    );
    let clock = format!("{:05.2}", t % 100.0);
    c.text(f, &clock, 204, 334, Style::bold(5), Ink::Black);
    let words = "TUSCHE  -  EVERY DOT THAT TURNS IS A COST  -  ";
    let wide = tusche::text::width(f, words, Style::bold(2)) + 12;
    c.rect(Rect::new(0, 380, SIDE as u32, 20), Ink::Black);
    let off = (t * 150.0) as i32 % wide;
    for k in 0..3 {
        c.text(f, words, k * wide - off, 383, Style::bold(2), Ink::White);
    }
}

/// A panel that takes everything and does nothing with it.
struct Sink {
    updates: usize,
}

impl Panel for Sink {
    fn present(&mut self, frame: &Frame, updates: &[Update]) -> Result<(), Refused> {
        black_box(frame.pixels.len());
        self.updates += updates.len();
        Ok(())
    }

    fn supports(&self, _: Mode) -> bool {
        true
    }
}

/// The millionths of a second one call of `run` takes: the best of seven runs of about a
/// twentieth of a second each.
fn time(mut run: impl FnMut()) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..7 {
        let (start, mut calls) = (Instant::now(), 0u32);
        while start.elapsed() < Duration::from_millis(50) {
            run();
            calls += 1;
        }
        best = best.min(start.elapsed().as_secs_f64() * 1e6 / calls as f64);
    }
    best
}

fn presenter(opts: Options) -> (Canvas, Presenter, Sink) {
    let area = Rect::new(0, 0, SIDE as u32, SIDE as u32);
    let mut canvas = Canvas::new(SIDE, SIDE);
    canvas.set_tiles(area, TILE);
    canvas.fill(Ink::White);
    canvas.take_damage(&mut Vec::new());
    let pace = Pace::looks(&Profile::default(), 60);
    let mut show = Presenter::new(area, TILE, pace, opts);
    show.redrawn_quick(&canvas.frame());
    (canvas, show, Sink { updates: 0 })
}

/// A picture of greys that moves a little at every look.
fn greys(w: usize, h: usize, t: usize) -> Vec<u8> {
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            ((x * 3 + y * 2 + t * 5) % 256) as u8
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let named = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(|name| format!("target/bench-{name}.txt"))
    };
    let font = Font::ink();
    let mut results: Vec<(&str, f64)> = Vec::new();

    // Drawing alone.
    {
        let mut canvas = Canvas::new(SIDE, SIDE);
        canvas.set_tiles(Rect::new(0, 0, SIDE as u32, SIDE as u32), TILE);
        let mut tick = 0u32;
        let us = time(|| {
            tick += 1;
            scene(&mut canvas, &font, tick as f32 / 60.0);
            black_box(canvas.pixels()[0]);
        });
        results.push(("draw a look", us));
    }

    // Drawing and sending, in three ways of presenting.
    let ways: [(&str, Options); 3] = [
        ("look and flush, tile by tile", Options::default()),
        (
            "look and flush, dot by dot",
            Options {
                per_dot: Some(120),
                ..Options::default()
            },
        ),
        (
            "look and flush, rest and top-up",
            Options {
                rest: Some(Rest {
                    each_tile: true,
                    foresee: Some(Default::default()),
                    ..Rest::default()
                }),
                top_up: Some(TopUp::default()),
                ..Options::default()
            },
        ),
    ];
    for (name, opts) in ways {
        let (mut canvas, mut show, mut panel) = presenter(opts);
        let mut tick = 0u64;
        let us = time(|| {
            tick += 1;
            scene(&mut canvas, &font, tick as f32 / 60.0);
            black_box(show.flush_canvas(tick * 16, &mut panel, &mut canvas));
        });
        black_box(panel.updates);
        results.push((name, us));
    }

    // A flush of a picture that has not changed: what standing still costs.
    {
        let (mut canvas, mut show, mut panel) = presenter(Options::default());
        scene(&mut canvas, &font, 1.0);
        let mut tick = 0u64;
        let us = time(|| {
            tick += 1;
            scene(&mut canvas, &font, 1.0);
            black_box(show.flush_canvas(tick * 16, &mut panel, &mut canvas));
        });
        results.push(("look and flush, nothing moved", us));
    }

    // A picture of greys onto dots: whole, at a whole and at a broken scale.
    for (name, num, den) in [("paint 160x144 at 2", 2, 1), ("paint 160x144 at 5/3", 5, 3)] {
        let view = View::scaled(160, 144, num, den);
        let (pattern, picture) = (Pattern::bayer4(), greys(160, 144, 0));
        let mut pixels = vec![255u8; view.pw * view.ph];
        let us = time(|| {
            let mut target = Target {
                pixels: &mut pixels,
                stride: view.pw,
                origin: (0, 0),
            };
            let area = (0, 0, view.pw, view.ph);
            paint(&mut target, &picture, &view, &pattern, (0, 0), area, 255);
            black_box(pixels[7]);
        });
        results.push((name, us));
    }

    // The same kept between looks: which tiles changed, and drawing those.
    {
        let view = View::scaled(160, 144, 5, 2);
        let mut surface = Surface::new(view, 16, Pattern::bayer4(), 6);
        let pictures: Vec<Vec<u8>> = (0..8).map(|t| greys(160, 144, t)).collect();
        let (mut changed, mut tick) = (Vec::new(), 0usize);
        let us = time(|| {
            tick += 1;
            surface.look(&pictures[tick % pictures.len()], &mut changed);
            for &i in &changed {
                black_box(surface.draw(i));
            }
        });
        results.push(("surface: look and draw", us));
    }

    // Changed tiles into rectangles.
    {
        let grid = tusche::Grid::new(60, 40);
        let tiles: Vec<usize> = (0..grid.len())
            .filter(|i| i % 7 < 3 || i % 61 == 0)
            .collect();
        let (mut scratch, mut cells) = (Default::default(), Vec::new());
        let us = time(|| {
            tusche::tiles::rects_into(
                &tiles,
                grid,
                6,
                tusche::Join::Runs,
                &mut scratch,
                &mut cells,
            );
            black_box(cells.len());
        });
        results.push(("tiles into rectangles", us));
    }

    let before: Vec<(String, f64)> = named("--against")
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{path}: {e} (run with --save first)"));
            text.lines()
                .filter_map(|l| l.rsplit_once('\t'))
                .filter_map(|(name, us)| Some((name.to_string(), us.parse().ok()?)))
                .collect()
        })
        .unwrap_or_default();
    let mut slower = Vec::new();
    for (name, us) in &results {
        let was = before.iter().find(|(n, _)| n == name).map(|(_, us)| *us);
        match was {
            Some(was) => {
                let moved = (us / was - 1.0) * 100.0;
                println!("{name:<34} {us:>9.1} us   was {was:>9.1}   {moved:+6.1}%");
                if moved > 25.0 {
                    slower.push(*name);
                }
            }
            None => println!("{name:<34} {us:>9.1} us"),
        }
    }
    if let Some(path) = named("--save") {
        let text: String = results
            .iter()
            .map(|(name, us)| format!("{name}\t{us:.3}\n"))
            .collect();
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{path}: {e}"));
        println!("kept as {path}");
    }
    if !slower.is_empty() {
        eprintln!("more than a quarter slower: {}", slower.join(", "));
        std::process::exit(1);
    }
}
