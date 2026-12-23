//! A font with and without its letters fitted to the dots, as a picture (PGM):
//! `cargo run --features truetype --example hinting -- out.pgm font.ttf:14 ...`

fn main() {
    #[cfg(feature = "truetype")]
    {
        use tusche::{face::LATIN, Canvas, Face, Font, Ink, Style};
        let mut args = std::env::args().skip(1);
        let out = args.next().unwrap_or_else(|| "hinting.pgm".into());
        let (w, h) = (640usize, 600usize);
        let mut c = Canvas::new(w, h);
        c.fill(Ink::White);
        let text = "Sphinx of black quartz, judge my vow. Égalité — 0123456789";
        let mut y = 8;
        for arg in args {
            let (path, px) = arg.rsplit_once(':').map_or((arg.as_str(), 14.0), |(p, s)| {
                (p, s.parse().unwrap_or(14.0))
            });
            let Ok(data) = std::fs::read(path) else {
                continue;
            };
            let (Ok(fitted), Ok(plain)) = (
                Face::from_ttf(&data, px, &LATIN),
                Face::from_ttf_unfitted(&data, px, &LATIN),
            ) else {
                continue;
            };
            c.text(
                &Font::ink(),
                &format!(
                    "{} at {px}: as drawn, then fitted",
                    path.rsplit('/').next().unwrap_or(path)
                ),
                8,
                y,
                Style::new(1),
                Ink::Black,
            );
            c.print(&plain, text, 8, y + 11, 1, Ink::Black);
            c.print(
                &fitted,
                text,
                8,
                y + 13 + plain.line_height(),
                1,
                Ink::Black,
            );
            y += 24 + 2 * plain.line_height();
        }
        let mut pgm = format!("P5\n{w} {h}\n255\n").into_bytes();
        pgm.extend_from_slice(c.pixels());
        std::fs::write(&out, pgm).expect("the picture could not be written");
    }
    #[cfg(not(feature = "truetype"))]
    eprintln!("this example needs the feature `truetype`");
}
