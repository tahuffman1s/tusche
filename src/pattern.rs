//! Greys as black and white dots.
//!
//! A [`Pattern`] is a small grid of thresholds laid over the screen again and again: the
//! dot at (x, y) is black when the grey there is below the threshold at
//! (x mod width, y mod height). The pattern is fixed to the screen and not to the picture,
//! so a part of the picture that does not change is the same dots in every picture, and
//! only what really changed needs to go to the panel. (Spreading the error from dot to dot
//! instead makes the whole picture boil at the slightest change.)

/// A grid of thresholds. Greys are 0 (black) to 255 (white); a threshold of 0 is a dot
/// that is never black, one of 256 a dot that always is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    w: usize,
    h: usize,
    t: Vec<u16>,
    /// For each grey, how many dots of the pattern are black.
    count: [u16; 256],
    /// For each count of black dots, the pattern as dots (0 or 255), `w * h` each.
    stamps: Vec<u8>,
}

impl Pattern {
    /// A pattern from its thresholds, row by row.
    pub fn from_thresholds(w: usize, h: usize, t: &[u16]) -> Pattern {
        assert!(
            w > 0 && h > 0 && t.len() == w * h,
            "a pattern is w by h thresholds"
        );
        let n = w * h;
        let mut count = [0u16; 256];
        for (g, c) in count.iter_mut().enumerate() {
            *c = t.iter().filter(|t| (g as u16) < **t).count() as u16;
        }
        // The dots of a count are those of the darkest grey that has it (the same for
        // every grey that has it: a lighter grey only ever takes dots away).
        let mut stamps = vec![255u8; (n + 1) * n];
        for g in (0..256usize).rev() {
            let c = count[g] as usize;
            for (i, t) in t.iter().enumerate() {
                stamps[c * n + i] = if (g as u16) < *t { 0 } else { 255 };
            }
        }
        Pattern {
            w,
            h,
            t: t.to_vec(),
            count,
            stamps,
        }
    }

    /// A pattern from the order of its dots, by steps: with `n` dots, the dot of rank `r`
    /// is black below the grey `(r + 1/2) * 256 / n`. Rank `n - 1` turns black first as a
    /// grey darkens. (With the 4 by 4 ordered pattern: 17 greys, thresholds 8 to 248.)
    pub fn stepped(w: usize, h: usize, ranks: &[u8]) -> Pattern {
        let n = (w * h) as u32;
        let t: Vec<u16> = ranks
            .iter()
            .map(|r| ((*r as u32 * 256 + 128) / n) as u16)
            .collect();
        Pattern::from_thresholds(w, h, &t)
    }

    /// A pattern from the order of its dots, by count: a grey has
    /// `round((255 - grey) * n / 255)` of the `n` dots black, those of the lowest ranks.
    /// Rank 0 turns black first as a grey darkens; white has none and black has all.
    pub fn counted(w: usize, h: usize, ranks: &[u8]) -> Pattern {
        let n = w * h;
        let blacks = |g: usize| ((255 - g) * n + 127) / 255;
        let t: Vec<u16> = ranks
            .iter()
            .map(|r| (0..256).find(|g| blacks(*g) <= *r as usize).unwrap_or(256) as u16)
            .collect();
        Pattern::from_thresholds(w, h, &t)
    }

    /// The 4 by 4 ordered (Bayer) pattern, by steps: 17 greys.
    pub fn bayer4() -> Pattern {
        Pattern::stepped(
            4,
            4,
            &[0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5],
        )
    }

    /// A 5 by 5 pattern, by count (26 greys), whose dots are spread as evenly as can be,
    /// also across its neighbours: found by placing each next dot in the biggest gap. For
    /// a picture shown at five panel dots to one of its own, every dot of the picture is
    /// one whole pattern and its edges stay sharp.
    pub fn spread5() -> Pattern {
        Pattern::counted(
            5,
            5,
            &[
                10, 21, 4, 23, 1, 6, 16, 8, 12, 20, 13, 24, 0, 17, 3, 5, 11, 19, 9, 22, 18, 2, 15,
                7, 14,
            ],
        )
    }

    /// A 3 by 3 pattern, by count (10 greys), from the middle out: for a picture at three
    /// panel dots to one of its own, a grey dot is a mark in its own square.
    pub fn centre3() -> Pattern {
        Pattern::counted(3, 3, &[6, 2, 7, 3, 0, 4, 8, 5, 1])
    }

    pub fn width(&self) -> usize {
        self.w
    }

    pub fn height(&self) -> usize {
        self.h
    }

    /// The thresholds of the pattern's row `y` (taken mod its height).
    #[inline]
    pub fn row(&self, y: usize) -> &[u16] {
        let y = y % self.h;
        &self.t[y * self.w..(y + 1) * self.w]
    }

    /// Whether the dot at (x, y) is black for `grey`.
    #[inline]
    pub fn black(&self, grey: u8, x: usize, y: usize) -> bool {
        (grey as u16) < self.t[(y % self.h) * self.w + x % self.w]
    }

    /// The dot at (x, y) for `grey`: 0 or 255.
    #[inline]
    pub fn dot(&self, grey: u8, x: usize, y: usize) -> u8 {
        if self.black(grey, x, y) {
            0
        } else {
            255
        }
    }

    /// How many of the pattern's dots are black for `grey`.
    #[inline]
    pub fn blacks(&self, grey: u8) -> usize {
        self.count[grey as usize] as usize
    }

    /// How many greys the pattern tells apart.
    pub fn greys(&self) -> usize {
        let mut seen: Vec<u16> = self.count.to_vec();
        seen.dedup();
        seen.len()
    }

    /// Row `y` (mod the height) of the pattern as dots (0 or 255) for `grey`.
    #[inline]
    pub fn stamp(&self, grey: u8, y: usize) -> &[u8] {
        let o = self.count[grey as usize] as usize * self.w * self.h + (y % self.h) * self.w;
        &self.stamps[o..o + self.w]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ordered_pattern_is_the_games_own() {
        // As Inkfiend and Inkblade have it: black when grey < rank * 16 + 8.
        const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
        let p = Pattern::bayer4();
        for g in 0..=255u8 {
            for y in 0..8 {
                for x in 0..8 {
                    let black = (g as i32) < BAYER[y % 4][x % 4] as i32 * 16 + 8;
                    assert_eq!(p.black(g, x, y), black, "grey {g} at {x},{y}");
                }
            }
        }
        assert_eq!(p.greys(), 17);
        assert_eq!(
            (p.blacks(0), p.blacks(128), p.blacks(64), p.blacks(255)),
            (16, 8, 12, 0)
        );
    }

    #[test]
    fn the_counted_patterns_are_inkboys_own() {
        const DITHER: [[u8; 5]; 5] = [
            [10, 21, 4, 23, 1],
            [6, 16, 8, 12, 20],
            [13, 24, 0, 17, 3],
            [5, 11, 19, 9, 22],
            [18, 2, 15, 7, 14],
        ];
        const DITHER3: [[u8; 3]; 3] = [[6, 2, 7], [3, 0, 4], [8, 5, 1]];
        let (p5, p3) = (Pattern::spread5(), Pattern::centre3());
        for g in 0..=255u8 {
            let blacks = ((255 - g as usize) * 25 + 127) / 255;
            let blacks3 = ((255 - g as usize) * 9 + 127) / 255;
            assert_eq!(p5.blacks(g), blacks);
            assert_eq!(p3.blacks(g), blacks3);
            for y in 0..5 {
                for x in 0..5 {
                    assert_eq!(
                        p5.black(g, x, y),
                        (DITHER[y][x] as usize) < blacks,
                        "grey {g}"
                    );
                    assert_eq!(p5.stamp(g, y)[x], p5.dot(g, x, y));
                }
            }
            for y in 0..3 {
                for x in 0..3 {
                    assert_eq!(
                        p3.black(g, x, y),
                        (DITHER3[y][x] as usize) < blacks3,
                        "grey {g}"
                    );
                }
            }
        }
        assert_eq!((p5.greys(), p3.greys()), (26, 10));
    }
}
