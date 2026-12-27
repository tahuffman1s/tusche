//! A short film of what Tusche does, as it would look on an e-ink panel: frames (PGM,
//! 25 a second) written into the folder given, to be joined by a tool such as ffmpeg:
//!
//! ```text
//! cargo run --release --features truetype --example showcase -- frames/
//! ffmpeg -framerate 25 -i frames/%04d.pgm -pix_fmt yuv420p showcase.mp4
//! ```
//!
//! The picture is drawn on a [`Canvas`] at every frame, sent by a [`Presenter`], and
//! shown by a [`SimPanel`]: what is filmed is the panel, dots on their way and shadows
//! included. The strip under it counts what went to the panel.

use tusche::face::LATIN;
use tusche::present::{Flush, Options, Presenter, Rest};
use tusche::{
    Canvas, Face, Font, Frame, Ink, Mode, Pace, Panel, Pattern, Profile, Rect, Refused, SimPanel,
    Style, Update,
};

const W: usize = 800;
const H: usize = 540;
const STRIP: usize = 60;
const TILE: u32 = 20;
const FRAME_MS: u64 = 40;

/// The simulated panel, and the rectangles it was last given (to draw them over the film).
struct Filmed {
    sim: SimPanel,
    sent: Vec<(Rect, u64)>,
    now: u64,
}

impl Panel for Filmed {
    fn present(&mut self, frame: &Frame, updates: &[Update]) -> Result<(), Refused> {
        self.sim.at(self.now).present(frame, updates)?;
        self.sent.extend(updates.iter().map(|u| (u.rect, self.now)));
        Ok(())
    }
}

struct Fonts {
    own: Font<'static>,
    small: Face,
    text: Face,
    big: Face,
    blue: Pattern,
}

/// A scene: when it starts (ms), what it says, and whether the rectangles sent are shown.
const SCENES: [(u64, &str, bool); 5] = [
    (0, "", false),
    (3200, "GREYS ARE DOTS, FIXED TO THE SCREEN", false),
    (10400, "ONLY THE TILES IN WHICH A DOT TURNED GO OUT", true),
    (
        17600,
        "LETTERS: BITMAPS, FITTED OUTLINES, SMOOTH GREYS",
        false,
    ),
    (25200, "", false),
];
const END: u64 = 28800;

fn turn(cx: f32, cy: f32, r: f32, a: f32) -> (i32, i32) {
    (
        (cx + r * a.cos()).round() as i32,
        (cy + r * a.sin()).round() as i32,
    )
}

fn draw(c: &mut Canvas, f: &Fonts, scene: usize, t: u64, totals: (u64, u64, u64)) {
    c.fill(Ink::White);
    let (start, caption, _) = SCENES[scene];
    let s = (t - start) as f32 / 1000.0;
    if !caption.is_empty() {
        c.rect(Rect::new(0, 0, W as u32, 44), Ink::Black);
        c.text_mid(
            &f.own,
            caption,
            Rect::new(0, 0, W as u32, 44),
            Style::bold(2).spaced(1),
            Ink::White,
        );
    }
    match scene {
        0 => {
            c.stepped(Rect::new(110, 130, 580, 190), 10, Ink::Black, Ink::White);
            c.text_mid(
                &f.own,
                "TUSCHE",
                Rect::new(110, 130, 580, 190),
                Style::bold(14).spaced(1),
                Ink::Black,
            );
            let line = "a low-level graphics API for e-ink";
            c.print_smooth(
                &f.big,
                line,
                (W as i32 - f.big.width_smooth(line)) / 2,
                350,
                0,
                255,
            );
            c.text_mid(
                &f.own,
                "EVERY DOT THAT TURNS IS A COST",
                Rect::new(0, 420, W as u32, 30),
                Style::new(2),
                Ink::Black,
            );
        }
        1 => {
            // Two ramps: the ordered pattern, and blue noise.
            c.text(&f.own, "ORDERED", 30, 62, Style::new(2), Ink::Black);
            c.text(&f.own, "BLUE NOISE", 30, 132, Style::new(2), Ink::Black);
            for k in 0..37 {
                let g = (k * 255 / 36) as u8;
                c.rect(Rect::new(170 + k * 16, 56, 16, 50), Ink::Dots(g));
            }
            c.set_pattern(f.blue.clone(), (0, 0));
            for k in 0..37 {
                let g = (k * 255 / 36) as u8;
                c.rect(Rect::new(170 + k * 16, 126, 16, 50), Ink::Dots(g));
            }
            c.set_pattern(Pattern::bayer4(), (0, 0));
            // A wall that stands still, and a thing that passes over it.
            for k in 0..20 {
                let g = 60 + ((k * 37) % 150) as u8;
                c.rect(Rect::new(k * 40, 210, 40, 250), Ink::Dots(g));
                c.rect(Rect::new(k * 40, 210, 2, 250), Ink::Black);
            }
            for row in 0..5 {
                c.rect(Rect::new(0, 210 + row * 50, W as u32, 2), Ink::Black);
            }
            let x = 60.0 + s * 98.0;
            let y = 335.0 + (s * 2.4).sin() * 60.0;
            c.disc(x as i32, y as i32, 56, Ink::Dots(210));
            c.ring(x as i32, y as i32, 56, 5, Ink::Black);
            c.disc(x as i32 - 18, y as i32 - 12, 7, Ink::Black);
            c.disc(x as i32 + 18, y as i32 - 12, 7, Ink::Black);
            c.rect(Rect::new(x as i32 - 20, y as i32 + 18, 40, 5), Ink::Black);
            c.text_mid(
                &f.own,
                "THE WALL IS THE SAME DOTS IN EVERY PICTURE: ONLY THE EDGE OF WHAT MOVES TURNS",
                Rect::new(0, 478, W as u32, 40),
                Style::new(1).spaced(1),
                Ink::Black,
            );
        }
        2 => {
            // Shapes that move, on a ground of dots.
            c.rect(Rect::new(0, 44, W as u32, 496), Ink::Dots(236));
            let a = s * 1.3;
            let tri: Vec<(i32, i32)> = (0..3)
                .map(|k| turn(170.0, 200.0, 105.0, a + k as f32 * 2.094))
                .collect();
            c.triangle(tri[0], tri[1], tri[2], Ink::Dots(120));
            for k in 0..3 {
                c.line(tri[k], tri[(k + 1) % 3], 3, Ink::Black);
            }
            let star: Vec<(i32, i32)> = (0..10)
                .map(|k| {
                    turn(
                        420.0,
                        190.0,
                        if k % 2 == 0 { 105.0 } else { 44.0 },
                        -a * 0.8 + k as f32 * 0.628,
                    )
                })
                .collect();
            c.polygon(&star, Ink::Black);
            let bx = 640.0 + (s * 1.9).sin() * 90.0;
            let by = 190.0 + (s * 2.7).cos() * 85.0;
            c.disc(bx as i32, by as i32, 46, Ink::White);
            c.ring(bx as i32, by as i32, 46, 8, Ink::Black);
            // A hand that goes round, and a bar that fills.
            for k in 0..12 {
                let (p, q) = (
                    turn(150.0, 420.0, 70.0, k as f32 * std::f32::consts::FRAC_PI_6),
                    turn(150.0, 420.0, 80.0, k as f32 * std::f32::consts::FRAC_PI_6),
                );
                c.line(p, q, 2, Ink::Black);
            }
            c.line((150, 420), turn(150.0, 420.0, 62.0, s * 2.2), 4, Ink::Black);
            c.disc(150, 420, 7, Ink::Black);
            c.stepped(Rect::new(290, 395, 470, 50), 4, Ink::Black, Ink::White);
            c.rect(
                Rect::new(298, 403, ((s / 7.2).min(1.0) * 454.0) as u32, 34),
                Ink::Dots(70),
            );
            c.text(
                &f.own,
                "THE GREY LINES ARE THE RECTANGLES GIVEN TO THE PANEL",
                290,
                470,
                Style::new(1).spaced(1),
                Ink::Black,
            );
        }
        3 => {
            c.text(
                &f.own,
                "The built-in font, in square dots: 0123456789",
                30,
                66,
                Style::new(2),
                Ink::Black,
            );
            c.text(
                &f.own,
                "BOLD, AND AT ANY WHOLE SIZE",
                30,
                96,
                Style::bold(3),
                Ink::Black,
            );
            c.print(
                &f.small,
                "An outline font fitted to the dots: stems are whole dots wide. 13 px",
                30,
                150,
                1,
                Ink::Black,
            );
            c.print(
                &f.text,
                "Crisp in black and white, for what moves. 20 px",
                30,
                180,
                1,
                Ink::Black,
            );
            c.print_smooth(
                &f.text,
                "The same face with smooth edges in greys, for what stands still.",
                30,
                216,
                0,
                255,
            );
            // A clock that runs, then stops: quick while it moves, cleaned when it rests.
            let run = s.min(4.6);
            let clock = format!("{:02}:{:05.2}", (run / 60.0) as u32, run % 60.0);
            c.stepped(Rect::new(30, 280, 330, 120), 6, Ink::Black, Ink::White);
            c.print_mid(&f.big, &clock, Rect::new(30, 280, 330, 120), 2, Ink::Black);
            let note = if s < 4.6 {
                "MOVING: THE QUICK MODE, BLACK AND WHITE"
            } else {
                "AT REST: SHOWN ONCE MORE IN GREYS, SHADOWS GONE"
            };
            c.text(&f.own, note, 390, 300, Style::new(1).spaced(1), Ink::Black);
            for (k, word) in ["BDF", "PSF", "TRUETYPE", "OPENTYPE"].iter().enumerate() {
                c.block(Rect::new(390 + k as i32 * 98, 340, 90, 40), 4, Ink::Black);
                c.text_mid(
                    &f.own,
                    word,
                    Rect::new(390 + k as i32 * 98, 340, 90, 40),
                    Style::new(1).spaced(1),
                    Ink::White,
                );
            }
            c.text(
                &f.own,
                "AN E-INK DOT TAKES AN EIGHTH OF A SECOND TO TURN.",
                30,
                440,
                Style::new(2),
                Ink::Black,
            );
            c.text(
                &f.own,
                "TUSCHE SENDS WHAT CHANGED, WHEN THE PANEL CAN TAKE IT.",
                30,
                470,
                Style::new(2),
                Ink::Black,
            );
        }
        _ => {
            c.text_mid(
                &f.own,
                "TUSCHE",
                Rect::new(0, 110, W as u32, 110),
                Style::bold(10).spaced(1),
                Ink::Black,
            );
            let lines = [
                format!("{} tiles sent in {} rectangles", totals.0, totals.1),
                format!("{} dots turned", totals.2),
                "no device was needed: the panel in this film is Tusche's own".to_string(),
            ];
            for (k, line) in lines.iter().enumerate() {
                c.print_smooth(
                    &f.text,
                    line,
                    (W as i32 - f.text.width_smooth(line)) / 2,
                    270 + k as i32 * 40,
                    0,
                    255,
                );
            }
            c.text_mid(
                &f.own,
                "PATTERNS  TILES  PACING  SHAPES  FONTS  A PANEL OF NUMBERS",
                Rect::new(0, 440, W as u32, 30),
                Style::new(2),
                Ink::Black,
            );
        }
    }
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "frames".into());
    std::fs::create_dir_all(&dir).expect("the folder could not be made");
    let ttf: &[u8] = include_bytes!("../tests/fixtures/AtkinsonHyperlegible-Regular.ttf");
    let face = |px: f32| Face::from_ttf(ttf, px, &LATIN).expect("the font");
    let fonts = Fonts {
        own: Font::ink(),
        small: face(13.0),
        text: face(20.0),
        big: face(28.0),
        blue: Pattern::blue(32, 3),
    };

    let area = Rect::new(0, 0, W as u32, H as u32);
    let mut canvas = Canvas::new(W, H);
    canvas.set_tiles(area, TILE);
    let profile = Profile::default();
    let pace = Pace::of(&profile);
    let rest = Rest {
        still_ms: 600,
        ..Rest::default()
    };
    let mut show = Presenter::new(
        area,
        TILE,
        pace,
        Options {
            rest: Some(rest),
            ..Options::default()
        },
    );
    let mut panel = Filmed {
        sim: SimPanel::new(W, H, profile),
        sent: Vec::new(),
        now: 0,
    };
    let mut strip = Canvas::new(W, STRIP);
    let (mut scene, mut rested, mut totals) = (usize::MAX, 0u64, (0u64, 0u64, 0u64));

    for n in 0..END / FRAME_MS {
        let t = n * FRAME_MS;
        panel.now = t;
        let now = SCENES.iter().rposition(|s| s.0 <= t).unwrap_or(0);
        if now != scene {
            // A new scene: the whole picture, with a flash, as a program shows a new screen.
            scene = now;
            let s = show.stats();
            totals = (s.tiles, s.updates, s.dots);
            draw(&mut canvas, &fonts, scene, t, totals);
            canvas.take_damage(&mut Vec::new());
            let _ = panel.sim.at(t).present(
                &canvas.frame(),
                &[Update {
                    rect: area,
                    mode: Mode::Flash,
                }],
            );
            show.redrawn(&canvas.frame());
        } else {
            draw(&mut canvas, &fonts, scene, t, totals);
            if let (Flush::Rested { .. }, _) = show.flush_canvas(t, &mut panel, &mut canvas) {
                rested = t;
            }
        }

        // The film: the panel as an eye would see it now, and the strip under it.
        let mut view = panel.sim.view(t);
        panel.sent.retain(|(_, at)| t - at < 200);
        if SCENES[scene].2 {
            for (r, _) in &panel.sent {
                for x in r.x..r.right() {
                    for y in [r.y, r.bottom() - 1] {
                        view[y as usize * W + x as usize] = 150;
                    }
                }
                for y in r.y..r.bottom() {
                    for x in [r.x, r.right() - 1] {
                        view[y as usize * W + x as usize] = 150;
                    }
                }
            }
        }
        let (s, wear) = (show.stats(), panel.sim.wear());
        strip.fill(Ink::Black);
        let state = if t.saturating_sub(rested) < 900 && rested > 0 {
            "CLEANED IN GREYS"
        } else if panel.sim.busy(t) {
            "DOTS TURNING"
        } else {
            "AT REST"
        };
        let counts = [
            format!("TILES {:>5}", s.tiles),
            format!("RECTS {:>3}", s.updates),
            format!("DOTS {:>7}", wear.quick_turns),
            state.to_string(),
        ];
        let mut x = 14;
        for line in &counts {
            strip.text(&fonts.own, line, x, 23, Style::new(2), Ink::White);
            x += tusche::text::width(&fonts.own, line, Style::new(2)) + 26;
        }
        let mut pgm = format!("P5\n{W} {}\n255\n", H + STRIP).into_bytes();
        pgm.extend_from_slice(&view);
        pgm.extend_from_slice(strip.pixels());
        std::fs::write(format!("{dir}/{n:04}.pgm"), pgm).expect("a frame could not be written");
    }
    let s = show.stats();
    eprintln!(
        "{} frames; {} tiles in {} rectangles, {} dots turned, {} refused",
        END / FRAME_MS,
        s.tiles,
        s.updates,
        s.dots,
        s.refused
    );
}
