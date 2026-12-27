//! Fonts that are not fonts: whatever bytes a reader of font files is given, it answers
//! with a font or with an error, and a font it answers with can be drawn.
//!
//! Sound fonts are damaged in thousands of made-up ways (the same ones at every run) and
//! read. `fuzz/` has the same readers for `cargo fuzz`, which looks for longer and
//! follows the code.

use tusche::{Canvas, Face, Ink, Rect};

/// Made-up numbers, the same at every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Numbers that readers trip over.
const SHARP: [&str; 10] = [
    "0",
    "-1",
    "1",
    "255",
    "4096",
    "65536",
    "2147483647",
    "-2147483648",
    "99999999999",
    "x",
];

/// `data` with a few bytes changed, cut out, doubled or overwritten.
fn damage(data: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut d = data.to_vec();
    for _ in 0..1 + rng.below(4) {
        if d.is_empty() {
            break;
        }
        let at = rng.below(d.len());
        match rng.below(6) {
            0 => d[at] = rng.next() as u8,
            1 => d[at] ^= 1 << rng.below(8),
            2 => d.truncate(at),
            3 => {
                let n = rng.below(16).min(d.len() - at);
                d.drain(at..at + n);
            }
            4 => {
                let n = rng.below(64).min(d.len() - at);
                let again = d[at..at + n].to_vec();
                d.splice(at..at, again);
            }
            _ => {
                let n = (1 + rng.below(4)).min(d.len() - at);
                let with = [0x00, 0xff, 0x7f, 0x80][rng.below(4)];
                d[at..at + n].fill(with);
            }
        }
    }
    d
}

/// A BDF font with one of its numbers made another.
fn renumber(text: &str, rng: &mut Rng) -> String {
    let mut words: Vec<String> = text.split(' ').map(str::to_string).collect();
    let numbers: Vec<usize> = (0..words.len())
        .filter(|&i| words[i].trim().parse::<i64>().is_ok())
        .collect();
    if let Some(&i) = numbers.get(rng.below(numbers.len())) {
        let end = if words[i].ends_with('\n') { "\n" } else { "" };
        words[i] = format!("{}{end}", SHARP[rng.below(SHARP.len())]);
    }
    words.join(" ")
}

/// Whatever was read is drawn: every letter it has, plain and smooth, on a small canvas
/// that cuts most of it off.
fn draw(face: &Face) {
    let mut c = Canvas::new(64, 48);
    c.set_tiles(Rect::new(0, 0, 64, 48), 16);
    let letters: String = (0u32..0x250)
        .chain(0x2500..0x2600)
        .filter_map(char::from_u32)
        .filter(|&ch| face.has(ch))
        .take(40)
        .collect();
    let _ = (face.ascent(), face.descent(), face.line_height());
    let _ = (face.width(&letters, 1), face.width_smooth(&letters));
    c.print(face, &letters, -3, 5, 1, Ink::Black);
    c.print(face, &letters, 60, 40, 2, Ink::White);
    c.print_smooth(face, &letters, 2, 20, 0, 255);
    c.print_mid(face, &letters, Rect::new(4, 4, 40, 30), 1, Ink::Black);
}

const BDF: &str = "STARTFONT 2.1
FONT -test-small-medium-r-normal--8-80-75-75-c-60-iso10646-1
SIZE 8 75 75
FONTBOUNDINGBOX 6 8 0 -2
STARTPROPERTIES 2
FONT_ASCENT 6
FONT_DESCENT 2
ENDPROPERTIES
CHARS 3
STARTCHAR A
ENCODING 65
SWIDTH 500 0
DWIDTH 6 0
BBX 5 6 0 0
BITMAP
20
50
88
F8
88
88
ENDCHAR
STARTCHAR g
ENCODING 103
SWIDTH 500 0
DWIDTH 6 0
BBX 5 7 0 -2
BITMAP
78
88
88
78
08
88
70
ENDCHAR
STARTCHAR wide
ENCODING 87
DWIDTH 12 0
BBX 11 2 1 0
BITMAP
FFE0
8020
ENDCHAR
ENDFONT
";

/// A PSF font of version 1: 256 letters 8 dots wide and `h` high, with a table of
/// characters.
fn psf1(h: u8) -> Vec<u8> {
    let mut d = vec![0x36, 0x04, 0x02, h];
    for g in 0..256usize {
        d.extend((0..h as usize).map(|row| (g * 7 + row * 13) as u8));
    }
    for g in 0..256u16 {
        d.extend(g.to_le_bytes());
        if g % 16 == 0 {
            d.extend(0xfffeu16.to_le_bytes());
            d.extend((0x300 + g).to_le_bytes());
        }
        d.extend(0xffffu16.to_le_bytes());
    }
    d
}

/// A PSF font of version 2: `count` letters `w` by `h`, with a table of characters.
fn psf2(count: u32, w: u32, h: u32) -> Vec<u8> {
    let size = h * w.div_ceil(8);
    let mut d = Vec::new();
    for v in [0x864a_b572, 0, 32, 1, count, size, h, w] {
        d.extend(v.to_le_bytes());
    }
    for g in 0..count * size {
        d.push((g * 31 + 5) as u8);
    }
    for g in 0..count {
        let mut buf = [0; 4];
        let ch = char::from_u32(0x20 + g).unwrap_or('?');
        d.extend(ch.encode_utf8(&mut buf).bytes());
        if g % 5 == 0 {
            d.push(0xfe);
            d.extend("é".bytes());
        }
        d.push(0xff);
    }
    d
}

#[test]
fn the_sound_fonts_are_read() {
    let bdf = Face::from_bdf(BDF).unwrap();
    assert!(bdf.has('A') && bdf.has('g') && bdf.has('W'));
    draw(&bdf);
    let one = Face::from_psf(&psf1(12)).unwrap();
    assert_eq!(one.line_height(), 12);
    draw(&one);
    let two = Face::from_psf(&psf2(96, 10, 18)).unwrap();
    assert!(two.has('A'));
    draw(&two);
}

#[test]
fn a_damaged_bdf_font_is_read_or_refused() {
    let mut rng = Rng(0x7475_7363_6865_0001);
    for round in 0..6000 {
        let text = if round % 2 == 0 {
            renumber(BDF, &mut rng)
        } else {
            String::from_utf8_lossy(&damage(BDF.as_bytes(), &mut rng)).into_owned()
        };
        if let Ok(face) = Face::from_bdf(&text) {
            draw(&face);
        }
    }
}

#[test]
fn a_damaged_psf_font_is_read_or_refused() {
    let mut rng = Rng(0x7475_7363_6865_0002);
    let sound = [psf1(8), psf1(16), psf2(64, 8, 16), psf2(40, 13, 9)];
    for round in 0..4000 {
        let mut data = damage(&sound[round % sound.len()], &mut rng);
        // The numbers of the header are where a reader is led astray.
        if round % 3 == 0 && data.len() >= 32 {
            let at = 4 * rng.below(8);
            let v = [0u32, 1, 7, 9, 255, 4097, 0x7fff_ffff, 0xffff_ffff][rng.below(8)];
            data[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        if let Ok(face) = Face::from_psf(&data) {
            draw(&face);
        }
    }
}

#[cfg(feature = "gzip")]
#[test]
fn a_damaged_packed_font_is_read_or_refused() {
    // Stored, not packed: a gzip file all the same.
    fn stored(data: &[u8]) -> Vec<u8> {
        let mut d = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
        for (i, part) in data.chunks(0xffff).enumerate() {
            let last = (i + 1) * 0xffff >= data.len();
            d.push(last as u8);
            d.extend((part.len() as u16).to_le_bytes());
            d.extend((!(part.len() as u16)).to_le_bytes());
            d.extend(part);
        }
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            }
        }
        d.extend((!crc).to_le_bytes());
        d.extend((data.len() as u32).to_le_bytes());
        d
    }
    let packed = stored(&psf1(8));
    assert!(Face::from_psf(&packed).is_ok());
    let mut rng = Rng(0x7475_7363_6865_0003);
    for _ in 0..2000 {
        if let Ok(face) = Face::from_psf(&damage(&packed, &mut rng)) {
            draw(&face);
        }
    }
}

#[cfg(feature = "truetype")]
#[test]
fn a_damaged_outline_font_is_read_or_refused() {
    const FONT: &[u8] = include_bytes!("fixtures/AtkinsonHyperlegible-Regular.ttf");
    let mut rng = Rng(0x7475_7363_6865_0004);
    for round in 0..100 {
        let mut data = damage(FONT, &mut rng);
        // The tables at the front say where everything else is.
        if round % 2 == 0 {
            let at = rng.below(400.min(data.len()));
            data[at] = rng.next() as u8;
        }
        let px = [9.0, 13.0, 22.0][round % 3];
        if let Ok(face) = Face::from_ttf(&data, px, &['a'..='z', 'A'..='Z']) {
            draw(&face);
        }
    }
}
