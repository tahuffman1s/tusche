//! Fonts from files: BDF, PSF and (with the feature `truetype`) TrueType and OpenType.
//!
//! A [`Face`] is a font whose letters each have their own size and place, read from a
//! file. Whatever the file, a face is bitmaps in the end: a dot is ink or it is not, so
//! that text can go to the panel in its quickest mode. A TrueType font is turned into
//! bitmaps once, at the size asked for.
//!
//! - **BDF** ([`Face::from_bdf`]): the text format of the X bitmap fonts. Letters may be
//!   of any width.
//! - **PSF** ([`Face::from_psf`]): the Linux console's fonts, versions 1 and 2, with or
//!   without their table of characters.
//! - **TrueType** ([`Face::from_ttf`]): outlines, cut to dots at half coverage. Fonts
//!   drawn for print are thin at small sizes; a font made for screens, or a bold cut,
//!   holds up better in black and white.
//!
//! Draw with [`Canvas::print`](crate::Canvas::print). The built-in font of square dots is
//! [`Font`](crate::Font), which has its own, simpler drawing.

use std::fmt;

/// One letter of a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// Its bitmap's size.
    pub w: usize,
    pub h: usize,
    /// Where the bitmap's left edge is from the pen, and its top edge above the line.
    pub left: i32,
    pub top: i32,
    /// How far the pen moves on.
    pub advance: i32,
    at: usize,
}

/// A font read from a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    ascent: i32,
    descent: i32,
    /// By character, in order.
    glyphs: Vec<(char, Glyph)>,
    /// Every bitmap's rows, each row whole bytes, the left dot in the highest bit.
    bits: Vec<u8>,
    /// The glyph for a character the face does not have.
    missing: Option<Glyph>,
}

/// Why a font could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontError(pub String);

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "the font could not be read: {}", self.0)
    }
}

impl std::error::Error for FontError {}

fn bad<T>(why: impl Into<String>) -> Result<T, FontError> {
    Err(FontError(why.into()))
}

/// The most a letter may measure, in dots: a guard against files that are not fonts.
const MOST: usize = 1024;

impl Face {
    fn new(ascent: i32, descent: i32) -> Face {
        Face {
            ascent,
            descent,
            glyphs: Vec::new(),
            bits: Vec::new(),
            missing: None,
        }
    }

    /// A letter and its rows (each `w.div_ceil(8)` bytes).
    fn add(&mut self, ch: char, mut g: Glyph, rows: &[u8]) {
        g.at = self.bits.len();
        self.bits.extend_from_slice(rows);
        self.glyphs.push((ch, g));
    }

    fn finish(mut self) -> Result<Face, FontError> {
        if self.glyphs.is_empty() {
            return bad("it has no letters");
        }
        // The first of a character wins.
        self.glyphs.sort_by_key(|g| g.0);
        self.glyphs.dedup_by_key(|g| g.0);
        self.missing = ['\u{fffd}', '?'].iter().find_map(|c| self.find(*c));
        Ok(self)
    }

    fn find(&self, ch: char) -> Option<Glyph> {
        self.glyphs
            .binary_search_by_key(&ch, |g| g.0)
            .ok()
            .map(|i| self.glyphs[i].1)
    }

    /// Dots above the line and below it, and from one line to the next.
    pub fn ascent(&self) -> i32 {
        self.ascent
    }

    pub fn descent(&self) -> i32 {
        self.descent
    }

    pub fn line_height(&self) -> i32 {
        self.ascent + self.descent
    }

    /// How many characters the face has.
    pub fn len(&self) -> usize {
        self.glyphs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }

    pub fn has(&self, ch: char) -> bool {
        self.find(ch).is_some()
    }

    /// A character's letter: its own, or the face's mark for one it does not have (its
    /// replacement character, else its question mark), or none.
    pub fn glyph(&self, ch: char) -> Option<Glyph> {
        self.find(ch).or(self.missing)
    }

    /// Row `y` of a glyph's bitmap: whole bytes, the left dot in the highest bit.
    pub fn row(&self, g: &Glyph, y: usize) -> &[u8] {
        let n = g.w.div_ceil(8);
        &self.bits[g.at + y * n..g.at + (y + 1) * n]
    }

    /// How wide a line of text is, each dot of the face `scale` panel dots.
    pub fn width(&self, s: &str, scale: i32) -> i32 {
        s.chars()
            .filter_map(|c| self.glyph(c))
            .map(|g| g.advance)
            .sum::<i32>()
            * scale
    }

    /// A font in the Glyph Bitmap Distribution Format.
    pub fn from_bdf(text: &str) -> Result<Face, FontError> {
        fn nums<const N: usize>(rest: &str, what: &str) -> Result<[i32; N], FontError> {
            let v: Vec<i32> = rest
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect();
            v.get(..N)
                .and_then(|v| v.try_into().ok())
                .ok_or_else(|| FontError(format!("a bad {what} line")))
        }
        if !text.trim_start().starts_with("STARTFONT") {
            return bad("not a BDF font");
        }
        let mut lines = text.lines().map(str::trim);
        let (mut bbox, mut ascent, mut descent) = ([0i32; 4], None, None);
        let mut face = Face::new(0, 0);
        while let Some(line) = lines.next() {
            let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            match key {
                "FONTBOUNDINGBOX" => bbox = nums(rest, key)?,
                "FONT_ASCENT" => ascent = Some(nums::<1>(rest, key)?[0]),
                "FONT_DESCENT" => descent = Some(nums::<1>(rest, key)?[0]),
                "STARTCHAR" => {
                    let (mut code, mut advance, mut bbx) = (None, None, bbox);
                    for line in lines.by_ref() {
                        let (key, rest) =
                            line.split_once(char::is_whitespace).unwrap_or((line, ""));
                        match key {
                            "ENCODING" => code = Some(nums::<1>(rest, key)?[0]),
                            "DWIDTH" => advance = Some(nums::<1>(rest, key)?[0]),
                            "BBX" => bbx = nums(rest, key)?,
                            "BITMAP" => break,
                            "ENDCHAR" => return bad("a letter without a bitmap"),
                            _ => {}
                        }
                    }
                    let [w, h, x, y] = bbx;
                    if w < 0 || h < 0 || w as usize > MOST || h as usize > MOST {
                        return bad("a letter of an impossible size");
                    }
                    let n = (w as usize).div_ceil(8);
                    let mut rows = Vec::with_capacity(n * h as usize);
                    for _ in 0..h {
                        let hex = lines
                            .next()
                            .ok_or_else(|| FontError("it ends in a bitmap".into()))?;
                        let mut row: Vec<u8> = (0..hex.len() / 2)
                            .filter_map(|k| u8::from_str_radix(hex.get(2 * k..2 * k + 2)?, 16).ok())
                            .collect();
                        if row.len() < hex.len() / 2 {
                            return bad("a bitmap that is not hexadecimal");
                        }
                        row.resize(n, 0);
                        rows.extend(row);
                    }
                    // A letter without a character (ENCODING -1) cannot be asked for.
                    if let Some(ch) = code
                        .and_then(|c| u32::try_from(c).ok())
                        .and_then(char::from_u32)
                    {
                        let g = Glyph {
                            w: w as usize,
                            h: h as usize,
                            left: x,
                            top: y + h,
                            advance: advance.unwrap_or(w + x),
                            at: 0,
                        };
                        face.add(ch, g, &rows);
                    }
                }
                _ => {}
            }
        }
        // Without the properties, the box around every letter says how high the font is.
        face.ascent = ascent.unwrap_or(bbox[1] + bbox[3]);
        face.descent = descent.unwrap_or(-bbox[3]);
        face.finish()
    }

    /// A PC Screen Font, version 1 or 2. Every letter is as wide as the font.
    pub fn from_psf(data: &[u8]) -> Result<Face, FontError> {
        let le32 = |at: usize| {
            data.get(at..at + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize)
        };
        // Where the bitmaps start, how many, bytes each, height and width, and whether a
        // table of characters follows them.
        let (start, count, size, h, w, table, two) =
            if data.starts_with(&[0x36, 0x04]) && data.len() >= 4 {
                let (mode, h) = (data[2], data[3] as usize);
                (
                    4,
                    if mode & 1 != 0 { 512 } else { 256 },
                    h,
                    h,
                    8,
                    mode & 6 != 0,
                    false,
                )
            } else if data.starts_with(&[0x72, 0xb5, 0x4a, 0x86]) && data.len() >= 32 {
                let f = |k: usize| le32(4 + 4 * k).unwrap_or(0);
                (f(1), f(3), f(4), f(5), f(6), f(2) & 1 != 0, true)
            } else {
                return bad("not a PSF font");
            };
        let n = w.div_ceil(8);
        if w == 0
            || h == 0
            || w > MOST
            || h > MOST
            || size < n * h
            || count == 0
            || count > 0x11_0000
        {
            return bad("a letter of an impossible size");
        }
        let end = start
            .checked_add(count.checked_mul(size).unwrap_or(usize::MAX))
            .filter(|e| *e <= data.len());
        let Some(end) = end else {
            return bad("it is shorter than it says");
        };
        // Which characters each bitmap is: its own number, or what the table says.
        let mut chars: Vec<Vec<char>> = vec![Vec::new(); count];
        if !table {
            chars
                .iter_mut()
                .enumerate()
                .for_each(|(i, c)| c.extend(char::from_u32(i as u32)));
        } else if two {
            // For each bitmap: characters in UTF-8, then (after 0xFE) sequences, to 0xFF.
            for (entry, c) in data[end..].split(|b| *b == 0xff).zip(chars.iter_mut()) {
                let single = entry.split(|b| *b == 0xfe).next().unwrap_or(&[]);
                c.extend(String::from_utf8_lossy(single).chars().filter(|ch| {
                    *ch != '\u{fffd}' || single.windows(3).any(|w| w == [0xef, 0xbf, 0xbd])
                }));
            }
        } else {
            // The same in 16 bits: characters, then (after 0xFFFE) sequences, to 0xFFFF.
            let mut i = 0;
            let mut seq = false;
            for pair in data[end..].chunks_exact(2) {
                match u16::from_le_bytes([pair[0], pair[1]]) {
                    0xffff => {
                        i += 1;
                        seq = false;
                        if i == count {
                            break;
                        }
                    }
                    0xfffe => seq = true,
                    v if !seq => chars[i].extend(char::from_u32(v as u32)),
                    _ => {}
                }
            }
        }
        // The line is taken to be a fifth of the height from the bottom.
        let descent = (h as i32 + 2) / 5;
        let mut face = Face::new(h as i32 - descent, descent);
        for (i, chars) in chars.iter().enumerate() {
            let at = start + i * size;
            let g = Glyph {
                w,
                h,
                left: 0,
                top: face.ascent,
                advance: w as i32,
                at: 0,
            };
            for (k, ch) in chars.iter().enumerate() {
                if k == 0 {
                    face.add(*ch, g, &data[at..at + n * h]);
                } else {
                    // Another character of the same bitmap.
                    let first = face.glyphs[face.glyphs.len() - 1].1;
                    face.glyphs.push((*ch, first));
                }
            }
        }
        face.finish()
    }

    /// A TrueType or OpenType font at `px` dots to the em, with the characters of
    /// `ranges` (see [`LATIN`]). A dot is ink where the outline covers half of it or
    /// more.
    #[cfg(feature = "truetype")]
    pub fn from_ttf(
        data: &[u8],
        px: f32,
        ranges: &[std::ops::RangeInclusive<char>],
    ) -> Result<Face, FontError> {
        Face::from_ttf_cut(data, px, ranges, 128)
    }

    /// As [`from_ttf`](Self::from_ttf), with the coverage (1 to 255) from which a dot is
    /// ink: lower makes thin strokes hold and the letters heavier.
    #[cfg(feature = "truetype")]
    pub fn from_ttf_cut(
        data: &[u8],
        px: f32,
        ranges: &[std::ops::RangeInclusive<char>],
        cut: u8,
    ) -> Result<Face, FontError> {
        if !(px.is_finite() && (2.0..=MOST as f32).contains(&px)) {
            return bad("a size that cannot be");
        }
        let font = fontdue::Font::from_bytes(data, fontdue::FontSettings::default())
            .map_err(|e| FontError(e.to_string()))?;
        let (ascent, descent) = match font.horizontal_line_metrics(px) {
            Some(m) => (m.ascent.round() as i32, (-m.descent).round() as i32),
            None => ((px * 0.8).round() as i32, (px * 0.2).round() as i32),
        };
        let mut face = Face::new(ascent, descent);
        for ch in ranges.iter().flat_map(|r| r.clone()) {
            if font.lookup_glyph_index(ch) == 0 {
                continue;
            }
            let (m, cover) = font.rasterize(ch, px);
            let n = m.width.div_ceil(8);
            let mut rows = vec![0u8; n * m.height];
            for (i, c) in cover.iter().enumerate() {
                if *c >= cut.max(1) {
                    let (x, y) = (i % m.width, i / m.width);
                    rows[y * n + x / 8] |= 0x80 >> (x % 8);
                }
            }
            let g = Glyph {
                w: m.width,
                h: m.height,
                left: m.xmin,
                top: m.ymin + m.height as i32,
                advance: m.advance_width.round() as i32,
                at: 0,
            };
            face.add(ch, g, &rows);
        }
        face.finish()
    }
}

/// The characters of western European languages: ASCII, Latin-1, and the quotes, dashes,
/// bullet and ellipsis of typeset text.
pub const LATIN: [std::ops::RangeInclusive<char>; 3] =
    [' '..='~', '\u{a0}'..='\u{ff}', '\u{2010}'..='\u{2026}'];

impl crate::Canvas {
    /// One line of text in a face, its top left corner at (x, y) (the line is the
    /// face's ascent below), each dot of the face `scale` panel dots square.
    pub fn print(&mut self, face: &Face, s: &str, x: i32, y: i32, scale: i32, ink: crate::Ink) {
        let (mut pen, line) = (x, y + face.ascent() * scale);
        for ch in s.chars() {
            let Some(g) = face.glyph(ch) else { continue };
            for row in 0..g.h {
                let bits = face.row(&g, row);
                let on = |col: usize| bits[col / 8] & (0x80 >> (col % 8)) != 0;
                // Runs of dots as one rectangle each.
                let mut col = 0;
                while col < g.w {
                    if !on(col) {
                        col += 1;
                        continue;
                    }
                    let start = col;
                    while col < g.w && on(col) {
                        col += 1;
                    }
                    let r = crate::Rect::new(
                        pen + (g.left + start as i32) * scale,
                        line + (row as i32 - g.top) * scale,
                        ((col - start) as i32 * scale) as u32,
                        scale as u32,
                    );
                    self.rect(r, ink);
                }
            }
            pen += g.advance * scale;
        }
    }

    /// A line of text in a face in the middle of `r`.
    pub fn print_mid(&mut self, face: &Face, s: &str, r: crate::Rect, scale: i32, ink: crate::Ink) {
        let x = r.x + (r.w as i32 - face.width(s, scale)) / 2;
        let y = r.y + (r.h as i32 - face.line_height() * scale) / 2;
        self.print(face, s, x, y, scale, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Canvas, Font, Ink, Style};

    const BDF: &str = "STARTFONT 2.1
FONT -test-tiny
SIZE 8 75 75
FONTBOUNDINGBOX 6 8 0 -2
STARTPROPERTIES 2
FONT_ASCENT 6
FONT_DESCENT 2
ENDPROPERTIES
CHARS 4
STARTCHAR L
ENCODING 76
SWIDTH 500 0
DWIDTH 5 0
BBX 4 6 0 0
BITMAP
80
80
80
80
80
F0
ENDCHAR
STARTCHAR comma
ENCODING 44
DWIDTH 3 0
BBX 2 3 0 -2
BITMAP
40
40
80
ENDCHAR
STARTCHAR question
ENCODING 63
DWIDTH 4 0
BBX 3 6 0 0
BITMAP
E0
20
40
40
00
40
ENDCHAR
STARTCHAR wide
ENCODING 9472
DWIDTH 10 0
BBX 10 1 0 2
BITMAP
FFC0
ENDCHAR
ENDFONT
";

    fn dots(c: &Canvas) -> Vec<(usize, usize)> {
        (0..c.height())
            .flat_map(|y| (0..c.width()).map(move |x| (x, y)))
            .filter(|(x, y)| c.pixels()[y * c.width() + x] == 0)
            .collect()
    }

    fn paper(w: usize, h: usize) -> Canvas {
        let mut c = Canvas::new(w, h);
        c.fill(Ink::White);
        c
    }

    #[test]
    fn a_bdf_font_keeps_each_letters_size_and_place() {
        let f = Face::from_bdf(BDF).unwrap();
        assert_eq!(
            (f.len(), f.ascent(), f.descent(), f.line_height()),
            (4, 6, 2, 8)
        );
        assert_eq!(f.width("L,L", 1), 13);
        assert_eq!(f.width("L─", 2), 30);
        let mut c = paper(24, 10);
        c.print(&f, "L,", 1, 1, 1, Ink::Black);
        // The L stands on the line (six below the top); the comma hangs two under it.
        let want = vec![
            (1, 1),
            (1, 2),
            (1, 3),
            (1, 4),
            (1, 5),
            (1, 6),
            (2, 6),
            (3, 6),
            (4, 6),
            (7, 6),
            (7, 7),
            (6, 8),
        ];
        let mut got = dots(&c);
        got.sort_by_key(|p| (p.0 > 4, p.1, p.0));
        assert_eq!(got, want);
        // A letter the font does not have is its question mark; one over a byte wide is whole.
        assert_eq!(f.glyph('é'), f.glyph('?'));
        let mut c = paper(24, 10);
        c.print(&f, "─", 2, 0, 1, Ink::Black);
        assert_eq!(dots(&c), (2..12).map(|x| (x, 3)).collect::<Vec<_>>());
        assert!(Face::from_bdf("hello").is_err());
        assert!(Face::from_bdf("STARTFONT 2.1\nENDFONT\n").is_err());
        assert!(Face::from_bdf(&BDF.replace("BBX 4 6 0 0", "BBX 4 60000 0 0")).is_err());
        assert!(
            Face::from_bdf(&BDF[..BDF.find("F0").unwrap()]).is_err(),
            "cut off in a bitmap"
        );
    }

    /// The built-in font as a PSF: version 2 with a table of characters, or version 1.
    fn psf(two: bool, table: bool) -> Vec<u8> {
        let font = Font::ink();
        let chars: Vec<char> = (' '..='~').chain("×·▶◀♥★".chars()).collect();
        let mut out: Vec<u8> = Vec::new();
        if two {
            out.extend([0x72, 0xb5, 0x4a, 0x86]);
            for v in [
                0u32,
                32,
                table as u32,
                if table { chars.len() as u32 } else { 256 },
                8,
                8,
                6,
            ] {
                out.extend(v.to_le_bytes());
            }
        } else {
            out.extend([0x36, 0x04, if table { 2 } else { 0 }, 8]);
        }
        let count = if two && table { chars.len() } else { 256 };
        for i in 0..count {
            // Without a table a bitmap's number is its character.
            let ch = if table {
                chars.get(i).copied()
            } else {
                char::from_u32(i as u32).filter(|c| (' '..='~').contains(c))
            };
            match ch {
                Some(ch) => out.extend(font.glyph(ch).iter().map(|r| r << 3)),
                None => out.extend([0u8; 8]),
            }
        }
        if table {
            for i in 0..count {
                let ch = chars.get(i).copied().unwrap_or('\u{2400}');
                if two {
                    out.extend(ch.to_string().bytes());
                    // The heart is also the letter for a second character, and for a sequence.
                    if ch == '♥' {
                        out.extend("♡".bytes());
                        out.extend([0xfe, b'<', b'3']);
                    }
                    out.push(0xff);
                } else {
                    out.extend((ch as u16).to_le_bytes());
                    out.extend(0xffffu16.to_le_bytes());
                }
            }
        }
        out
    }

    #[test]
    fn a_psf_font_draws_the_dots_of_the_built_in_font_it_was_made_from() {
        // Version 2 says how wide its letters are (six here); version 1's are always eight.
        for (two, wide) in [(true, 6), (false, 8)] {
            let f = Face::from_psf(&psf(two, true)).unwrap();
            assert_eq!((f.line_height(), f.width("ab", 3)), (8, 2 * wide * 3));
            let (mut c, mut own) = (paper(200, 12), paper(200, 12));
            c.print(&f, "Tusche 5×7 ♥", 2, 1, 1, Ink::Black);
            own.text(
                &Font::ink(),
                "Tusche 5×7 ♥",
                2,
                1,
                Style::new(1).spaced(wide - 6),
                Ink::Black,
            );
            assert!(
                c.pixels() == own.pixels(),
                "version {} with a table",
                if two { 2 } else { 1 }
            );
        }
        let f = Face::from_psf(&psf(true, true)).unwrap();
        assert_eq!(f.glyph('♡'), f.glyph('♥'));
        assert!(
            !f.has('<') || f.glyph('<') != f.glyph('♥'),
            "a sequence is not a character"
        );
        // Without a table: a bitmap's number is its character.
        for two in [true, false] {
            let f = Face::from_psf(&psf(two, false)).unwrap();
            let (mut c, mut own) = (paper(80, 12), paper(80, 12));
            c.print(&f, "Plain~", 2, 1, 1, Ink::Black);
            own.text(
                &Font::ink(),
                "Plain~",
                2,
                1,
                Style::new(1).spaced(if two { 0 } else { 2 }),
                Ink::Black,
            );
            assert!(c.pixels() == own.pixels());
            assert_eq!(f.len(), 256);
        }
        assert!(Face::from_psf(b"not a font").is_err());
        let whole = psf(true, false);
        assert!(
            Face::from_psf(&whole[..whole.len() - 9]).is_err(),
            "shorter than it says"
        );
        assert!(Face::from_psf(&[0x36, 0x04, 0, 0]).is_err());
    }

    #[test]
    fn a_face_is_scaled_clipped_and_centred() {
        let f = Face::from_bdf(BDF).unwrap();
        let mut c = paper(40, 30);
        c.print(&f, "L", 0, 0, 3, Ink::Black);
        assert_eq!(dots(&c).len(), 9 * 9);
        c.print(&f, "LLLLLLLLLLLL", -7, 25, 3, Ink::Black);
        let mut c = paper(40, 30);
        c.print_mid(&f, "L", crate::Rect::new(0, 0, 40, 30), 1, Ink::Black);
        assert_eq!(dots(&c)[0], (17, 11));
    }
}
