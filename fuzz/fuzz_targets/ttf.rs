#![no_main]
//! Any bytes as a TrueType font: a font or an error, never a panic.

use libfuzzer_sys::fuzz_target;
use tusche::{Canvas, Face, Ink, Rect};

fuzz_target!(|data: &[u8]| {
    // The first byte says how large.
    let Some((&size, font)) = data.split_first() else {
        return;
    };
    let px = 6.0 + (size % 40) as f32;
    if let Ok(face) = Face::from_ttf(font, px, &['a'..='z', '0'..='9']) {
        draw(&face);
    }
});

/// Whatever was read is drawn, on a canvas that cuts most of it off.
fn draw(face: &Face) {
    let mut c = Canvas::new(64, 48);
    c.set_tiles(Rect::new(0, 0, 64, 48), 16);
    let letters: String = (0x20u32..0x250)
        .filter_map(char::from_u32)
        .filter(|&ch| face.has(ch))
        .take(40)
        .collect();
    let _ = (face.width(&letters, 1), face.width_smooth(&letters));
    c.print(face, &letters, -3, 5, 1, Ink::Black);
    c.print(face, &letters, 60, 40, 2, Ink::White);
    c.print_smooth(face, &letters, 2, 20, 0, 255);
}
