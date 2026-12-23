//! Tusche's shapes and letters on one canvas, written as a picture (PGM) to the path
//! given: `cargo run --example shapes -- shapes.pgm`.

use tusche::{text, Canvas, Font, Ink, Rect, Style};

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "shapes.pgm".into());
    let (w, h) = (800usize, 480usize);
    let mut c = Canvas::new(w, h);
    c.set_tiles(Rect::new(0, 0, w as u32, h as u32), 40);
    c.fill(Ink::White);
    let f = Font::ink();

    c.stepped(Rect::new(16, 16, 768, 76), 6, Ink::Black, Ink::White);
    c.text(&f, "TUSCHE", 40, 34, Style::bold(6).spaced(1), Ink::Black);
    c.text(
        &f,
        "greys as dots · shapes · letters",
        330,
        48,
        Style::new(2),
        Ink::Black,
    );

    // Seventeen greys of the built-in pattern, as dots.
    for k in 0..17 {
        c.rect(
            Rect::new(16 + k * 45, 110, 45, 60),
            Ink::Dots((k * 255 / 16) as u8),
        );
    }
    c.outline(Rect::new(16, 110, 765, 60), 2, Ink::Black);

    c.disc(90, 270, 60, Ink::Dots(96));
    c.ring(90, 270, 60, 6, Ink::Black);
    c.triangle((190, 330), (310, 330), (250, 210), Ink::Dots(180));
    c.polygon(
        &[
            (350, 210),
            (470, 230),
            (430, 270),
            (480, 330),
            (360, 320),
            (390, 265),
        ],
        Ink::Black,
    );
    for k in 0..9 {
        c.line(
            (520, 330),
            (520 + k * 30, 210),
            1 + k as u32 % 3,
            Ink::Black,
        );
    }

    // A small picture from rows of letters: `#` ink, `+` a grey, anything else nothing.
    let rows = [
        " ## ## ", "#######", "#+#####", "#######", " ##### ", "  ###  ", "   #   ",
    ];
    let heart: Vec<u8> = rows
        .concat()
        .bytes()
        .map(|b| match b {
            b'#' => 0,
            b'+' => 255,
            _ => 9,
        })
        .collect();
    c.sprite(&heart, 7, Some(9), 40, 360, 8);
    c.block(Rect::new(120, 360, 230, 96), 8, Ink::Black);
    c.text_mid(
        &f,
        "É ★ ♥ ▶",
        Rect::new(120, 360, 230, 96),
        Style::bold(4),
        Ink::White,
    );
    for (i, line) in text::wrap_cut(
        "Drawing the same thing twice damages nothing: only tiles in which a dot turned go out.",
        34,
        4,
    )
    .iter()
    .enumerate()
    {
        c.text(
            &f,
            line,
            370,
            364 + i as i32 * 22,
            Style::new(2),
            Ink::Black,
        );
    }

    let mut tiles = Vec::new();
    c.take_damage(&mut tiles);
    eprintln!("{} of {} tiles drawn in", tiles.len(), c.grid().len());
    let mut out = format!("P5\n{w} {h}\n255\n").into_bytes();
    out.extend_from_slice(c.pixels());
    std::fs::write(&path, out).expect("the picture could not be written");
}
