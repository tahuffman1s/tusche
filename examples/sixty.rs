//! Sixty looks a second, several ways, side by side on simulated panels, as a film: raw
//! grey frames on standard output, sixty a second.
//!
//! ```text
//! cargo run --release --example sixty | ffmpeg -f rawvideo -pix_fmt gray -s 2470x520 \
//!     -r 60 -i - -pix_fmt yuv420p sixty.mp4
//! cargo run --release --example sixty -- --measure      # the numbers only
//! TUSCHE_RUSHED=6 cargo run --release --example sixty -- --measure
//! ```
//!
//! The same picture moves on all three. The first panel has it as the programs have had
//! it: looked at 25 times a second, a tile again when the panel has shown it (0.12 s).
//! The second is looked at 60 times a second and sent tile by tile at once, so dots are
//! turned round on their way. The third is sent dot by dot
//! ([`Options::per_dot`](tusche::present::Options)): each dot is asked to turn only when
//! it has arrived. Under each: how far the panel is from the picture as it should be at
//! that moment, on average. The second half is the same, four times slower.
//!
//! The last two panels have a direct mode and a top-up ([`Mode::Direct`](tusche::Mode),
//! [`Mode::TopUp`](tusche::Mode)): the picture goes by its speed on both, and on the last
//! what was left short is topped up, what still moves too. With `--measure` the shadows
//! each way leaves are printed (what the dots are off, of 255, on average) and the most
//! a dot is owed. `TUSCHE_RUSHED` sets how much more the ink leaves of a dot that is
//! turned round on its way (0 as it comes): there the ways differ most.

use std::io::Write;

use tusche::ghost::Weights;
use tusche::present::{BySpeed, Options, Presenter, TopUp};
use tusche::{Canvas, Font, Ink, Leave, Pace, Profile, Rect, SimPanel, Style};

const SIDE: usize = 400;
const TILE: u32 = 20;
const W: usize = 10 + 6 * 410;
const H: usize = 520;
/// A tick of the film's clock: a 240th of a second, in millionths.
const TICK: u64 = 1_000_000 / 240;

/// The picture at `t` seconds.
fn scene(c: &mut Canvas, f: &Font, t: f32) {
    c.fill(Ink::White);
    c.rect(Rect::new(0, 0, SIDE as u32, 250), Ink::Dots(232));
    // A ball that bounces.
    let (span, r) = (SIDE as f32 - 80.0, 34);
    let saw = |v: f32| (v.rem_euclid(2.0) - 1.0).abs();
    let (x, y) = (40.0 + saw(t * 0.83) * span, 44.0 + saw(t * 1.31) * 160.0);
    c.disc(x as i32, y as i32, r, Ink::White);
    c.ring(x as i32, y as i32, r, 6, Ink::Black);
    c.disc(x as i32 - 11, y as i32 - 8, 5, Ink::Black);
    c.disc(x as i32 + 11, y as i32 - 8, 5, Ink::Black);
    c.rect(Rect::new(x as i32 - 12, y as i32 + 12, 24, 4), Ink::Black);
    // Three blades that turn.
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
    c.disc(110, 322, 9, Ink::Black);
    // A bar that slides, and a clock.
    c.stepped(Rect::new(200, 270, 184, 44), 4, Ink::Black, Ink::White);
    c.rect(
        Rect::new(208 + (saw(t * 1.1) * 120.0) as i32, 278, 48, 28),
        Ink::Dots(90),
    );
    c.text(
        f,
        &format!("{:05.2}", t % 100.0),
        204,
        334,
        Style::bold(5),
        Ink::Black,
    );
    // Words that run.
    let words = "TUSCHE  -  EVERY DOT THAT TURNS IS A COST  -  ";
    let wide = tusche::text::width(f, words, Style::bold(2)) + 12;
    c.rect(Rect::new(0, 380, SIDE as u32, 20), Ink::Black);
    let off = (t * 150.0) as i32 % wide;
    for k in 0..3 {
        c.text(f, words, k * wide - off, 383, Style::bold(2), Ink::White);
    }
}

struct Way {
    name: &'static str,
    note: &'static str,
    /// How often the picture is looked at (in ticks).
    every: u64,
    canvas: Canvas,
    show: Presenter,
    panel: SimPanel,
    /// The sum of how wrong the panel was at each frame, and how many frames.
    wrong: (f64, u64),
    /// The same for the share of dots that are far from what they should be (more than
    /// a third of the way from black to white): what an eye reads as wrong or blurred.
    far: f64,
    /// The same for the shadows on the panel: what its dots are off, of 255.
    shadows: f64,
}

impl Way {
    fn new(
        name: &'static str,
        note: &'static str,
        every: u64,
        pace: Pace,
        opts: Options,
        ink: tusche::sim::Ink,
    ) -> Way {
        let area = Rect::new(0, 0, SIDE as u32, SIDE as u32);
        let mut canvas = Canvas::new(SIDE, SIDE);
        canvas.set_tiles(area, TILE);
        canvas.fill(Ink::White);
        canvas.take_damage(&mut Vec::new());
        let mut show = Presenter::new(area, TILE, pace, opts);
        show.redrawn_quick(&canvas.frame());
        Way {
            name,
            note,
            every,
            canvas,
            show,
            panel: if std::env::var("TUSCHE_NO_TURN").is_ok() {
                SimPanel::new(SIDE, SIDE, Profile::default()).without_turning()
            } else {
                SimPanel::new(SIDE, SIDE, Profile::default())
            }
            .with_ink(ink),
            wrong: (0.0, 0),
            far: 0.0,
            shadows: 0.0,
        }
    }
}

fn main() {
    let profile = Profile::default();
    let font = Font::ink();
    // As the programs have had it: a tile again when the quick mode has shown it.
    let steady = Pace {
        gap_ms: 120,
        max_in_flight: 32,
        flight_ms: 300,
        leave: Leave::Together,
        ..Pace::default()
    };
    let fast = Pace::looks(&profile, 60);
    let turn = std::env::var("TUSCHE_TURN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let by_speed = Options {
        by_speed: Some(BySpeed {
            dot_ms: profile.quick_ms,
            turn_percent: turn,
        }),
        ..Options::default()
    };
    let per_dot = Options {
        per_dot: Some(profile.quick_ms),
        ..Options::default()
    };
    // The ink: as it comes, or leaving more of a dot turned round on its way.
    let ink = tusche::sim::Ink {
        rushed: std::env::var("TUSCHE_RUSHED")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        ..tusche::sim::Ink::default()
    };
    // What the count of shadows goes by: the ink's own numbers, as a panel that was
    // measured (`tusche::ghost::fit`) would have them.
    let weights = Weights {
        turn: ink.shadow,
        rushed: ink.rushed,
        most: ink.most,
        grey_keeps: ink.grey_keeps,
        top_up_keeps: ink.top_up_keeps,
    };
    let held = Options {
        by_speed: Some(BySpeed {
            dot_ms: profile.quick_ms,
            turn_percent: 0,
        }),
        ..Options::default()
    };
    let topped = Options {
        top_up: Some(TopUp {
            weights,
            turn_ms: profile.quick_ms,
            takes_ms: profile.top_up_ms(),
            moving: true,
            ..TopUp::default()
        }),
        ..held
    };
    let mut ways = [
        Way::new(
            "25 A SECOND, TILE BY TILE",
            "A TILE AGAIN AFTER 0.12 S: AS THE GAMES ARE NOW",
            240 * 40 / 1000 + 1,
            steady,
            Options::default(),
            ink,
        ),
        Way::new(
            "60 A SECOND, TILE BY TILE",
            "DOTS ARE TURNED ROUND ON THEIR WAY",
            4,
            fast,
            Options::default(),
            ink,
        ),
        Way::new(
            "60 A SECOND, DOT BY DOT",
            "A DOT IS ASKED TO TURN ONLY WHEN IT HAS ARRIVED",
            4,
            fast,
            per_dot,
            ink,
        ),
        Way::new(
            "60 A SECOND, BY ITS SPEED",
            "AT ONCE WHERE IT MOVES GENTLY, HELD WHERE FAST",
            4,
            fast,
            by_speed,
            ink,
        ),
        Way::new(
            "BY ITS SPEED, DIRECT",
            "A DOT DRIVEN STRAIGHT THERE, NONE TURNED ROUND",
            4,
            fast,
            held,
            ink,
        ),
        Way::new(
            "THE SAME, TOPPED UP",
            "WHAT WAS LEFT SHORT IS DRIVEN A LITTLE FURTHER",
            4,
            fast,
            topped,
            ink,
        ),
    ];
    for w in &mut ways[4..] {
        w.panel.set_direct(true);
    }
    ways[5].panel.set_top_up(true);
    let measure = std::env::args().any(|a| a == "--measure");
    let mut want = Canvas::new(SIDE, SIDE);
    let mut page = Canvas::new(W, H);
    let mut out = std::io::stdout().lock();
    // Six seconds of quick movement, six of gentle (a third of the speed), then three
    // of the quick again, four times slower.
    let parts: [(u64, f32, bool, &str); 3] = [
        (6 * 240, 1.0, false, "QUICK MOVEMENT"),
        (6 * 240, 0.3, false, "GENTLE MOVEMENT: A THIRD OF THE SPEED"),
        (3 * 240, 1.0, true, "QUICK MOVEMENT, FOUR TIMES SLOWER"),
    ];
    let total: u64 = parts.iter().map(|p| p.0).sum();
    let (mut part, mut part_end, mut t) = (0, parts[0].0, 0.0f32);
    for tick in 0..total {
        if tick == part_end {
            report(&ways, parts[part].3);
            part += 1;
            part_end += parts[part].0;
            ways.iter_mut()
                .for_each(|w| (w.wrong, w.far, w.shadows) = ((0.0, 0), 0.0, 0.0));
        }
        let (_, speed, slowed, head) = parts[part];
        // The picture's own time goes at the part's speed.
        t += speed * TICK as f32 / 1e6;
        let ms = tick * TICK / 1000;
        for w in ways.iter_mut() {
            if tick % w.every == 0 {
                scene(&mut w.canvas, &font, t);
                w.panel.at(ms);
                w.show.flush_canvas(ms, &mut w.panel, &mut w.canvas);
            }
        }
        if !slowed && tick % 4 != 0 {
            continue;
        }
        // A frame of the film: the three panels as an eye would see them now.
        scene(&mut want, &font, t);
        page.fill(Ink::White);
        page.rect(Rect::new(0, 0, W as u32, 34), Ink::Black);
        page.text_mid(
            &font,
            head,
            Rect::new(0, 0, W as u32, 34),
            Style::bold(2).spaced(1),
            Ink::White,
        );
        let mut frame = page.pixels().to_vec();
        for (k, w) in ways.iter_mut().enumerate() {
            let (x0, y0) = (10 + k * 410, 46);
            let view = w.panel.view(ms);
            let off: u64 = view
                .iter()
                .zip(want.pixels())
                .map(|(a, b)| a.abs_diff(*b) as u64)
                .sum();
            w.wrong.0 += off as f64 / (255.0 * view.len() as f64);
            w.far += view
                .iter()
                .zip(want.pixels())
                .filter(|(a, b)| a.abs_diff(**b) > 85)
                .count() as f64
                / view.len() as f64;
            w.wrong.1 += 1;
            w.shadows +=
                w.panel
                    .shadows_in(Rect::new(0, 0, SIDE as u32, SIDE as u32)) as f64
                    / view.len() as f64;
            for row in 0..SIDE {
                frame[(y0 + row) * W + x0..(y0 + row) * W + x0 + SIDE]
                    .copy_from_slice(&view[row * SIDE..(row + 1) * SIDE]);
            }
        }
        // The words under each panel, drawn on the page and laid over the frame.
        page.fill(Ink::White);
        for (k, w) in ways.iter().enumerate() {
            let x = 10 + k as i32 * 410;
            let (s, wear) = (w.show.stats(), w.panel.wear());
            page.outline(
                Rect::new(x - 2, 44, SIDE as u32 + 4, SIDE as u32 + 4),
                2,
                Ink::Black,
            );
            page.text(&font, w.name, x, 456, Style::bold(2), Ink::Black);
            page.text(&font, w.note, x, 478, Style::new(1).spaced(1), Ink::Black);
            let wrong = 100.0 * w.wrong.0 / w.wrong.1.max(1) as f64;
            let line = format!(
                "WRONG {wrong:4.1}%  SENT {:>4}  TURNED ROUND {:>6}",
                s.presents, wear.turned_round
            );
            page.text(&font, &line, x, 494, Style::new(1).spaced(1), Ink::Black);
        }
        for (i, p) in page.pixels().iter().enumerate() {
            let (x, y) = (i % W, i / W);
            let inside =
                (46..46 + SIDE).contains(&y) && (10..W).contains(&x) && (x - 10) % 410 < SIDE;
            if !inside && y >= 34 {
                frame[i] = *p;
            }
        }
        if !measure {
            out.write_all(&frame)
                .expect("the frame could not be written");
        }
    }
    report(&ways, parts[part].3);
}

/// How each way did in a part of the film, on standard error.
fn report(ways: &[Way], part: &str) {
    eprintln!("{part}");
    for w in ways {
        let (s, wear) = (w.show.stats(), w.panel.wear());
        eprintln!(
            "  {:<28} wrong {:4.1}%  far off {:4.1}%  shadows {:5.2}  calls so far {:>4} ({} refused)  dots turned {:>7}  turned round {:>7}  topped up {:>6}  owed at most {:>3} ms",
            w.name,
            100.0 * w.wrong.0 / w.wrong.1.max(1) as f64,
            100.0 * w.far / w.wrong.1.max(1) as f64,
            w.shadows / w.wrong.1.max(1) as f64,
            s.presents,
            s.refused,
            wear.quick_turns,
            wear.turned_round,
            wear.top_ups,
            w.panel.owed_most()
        );
    }
}
