//! A line of text in each font given, written as a picture (PGM):
//! `cargo run --all-features --example fonts -- out.pgm font.bdf font.psf font.ttf:24`
//! (a TrueType font's size after a colon; needs the feature `truetype`).

use tusche::{Canvas, Face, Font, Ink, Style};

fn load(arg: &str) -> Result<Face, Box<dyn std::error::Error>> {
    let (path, px) = arg
        .rsplit_once(':')
        .map_or((arg, 24.0), |(p, s)| (p, s.parse().unwrap_or(24.0)));
    let data = std::fs::read(path)?;
    if data.starts_with(b"STARTFONT") {
        return Ok(Face::from_bdf(std::str::from_utf8(&data)?)?);
    }
    if data.starts_with(&[0x36, 0x04])
        || data.starts_with(&[0x72, 0xb5, 0x4a, 0x86])
        || data.starts_with(&[0x1f, 0x8b])
    {
        return Ok(Face::from_psf(&data)?);
    }
    #[cfg(feature = "truetype")]
    return Ok(Face::from_ttf(&data, px, &tusche::face::LATIN)?);
    #[cfg(not(feature = "truetype"))]
    Err(
        format!("{path}: not BDF or PSF (and {px} px TrueType needs the feature `truetype`)")
            .into(),
    )
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "fonts.pgm".into());
    let (w, h) = (800usize, 560usize);
    let mut c = Canvas::new(w, h);
    c.fill(Ink::White);
    let own = Font::ink();
    c.text(
        &own,
        "The built-in font: Sphinx of black quartz, judge my vow. 0123456789",
        12,
        10,
        Style::new(2),
        Ink::Black,
    );
    let mut y = 40;
    for arg in args {
        match load(&arg) {
            Ok(face) => {
                let name = arg.rsplit('/').next().unwrap_or(&arg);
                c.text(
                    &own,
                    &format!("{name} ({} letters)", face.len()),
                    12,
                    y,
                    Style::new(1),
                    Ink::Black,
                );
                c.print(
                    &face,
                    "Sphinx of black quartz, judge my vow. Égalité — 0123456789",
                    12,
                    y + 12,
                    1,
                    Ink::Black,
                );
                y += 12 + face.line_height() + 14;
                if face.is_smooth() {
                    // The same in the panel's greys, for text that stands still.
                    c.print_smooth(
                        &face,
                        "Sphinx of black quartz, judge my vow. Égalité — 0123456789",
                        12,
                        y - 12,
                        0,
                        255,
                    );
                    y += face.line_height() + 6;
                }
            }
            Err(e) => eprintln!("{arg}: {e}"),
        }
    }
    let mut pgm = format!("P5\n{w} {h}\n255\n").into_bytes();
    pgm.extend_from_slice(c.pixels());
    std::fs::write(&out, pgm).expect("the picture could not be written");
}
