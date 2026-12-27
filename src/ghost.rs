//! Shadows foreseen: what the quick modes leave on the panel, kept count of as it builds
//! up, so that a picture is cleaned where a shadow would be seen and nowhere else.
//!
//! A quick mode does not take a dot all the way: a little of what it was stays, more when
//! the dot was turned again before it had arrived, and it adds up over turns one way and
//! cancels over turns back. A [`Ghost`] keeps that sum for every dot of a picture, from
//! what the presenter sends, in the same unit on every panel: parts of 255 of the way from
//! black to white. A grey update takes most of it away, a flash all of it.
//!
//! How much a turn leaves is the panel's own, and not known without measuring it. The
//! [`Weights`] say what is assumed: as they come, more than a common panel leaves, so that
//! a panel nobody measured is cleaned too often rather than too seldom. [`fit`] finds
//! the weights that best foretell what a panel was measured to show; on the simulated
//! panel ([`crate::sim`]) that is how the method is tried on inks unlike each other.
//!
//! A shadow is seen on a flat part of the picture and lost in a busy one, so what a tile
//! is said to show ([`Ghost::seen`]) counts a dot twice where the picture is flat round it.

#[allow(unused_imports)]
use crate::prelude::*;

use crate::panel::{Mode, Rect};

/// What a panel is taken to leave. See the module text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weights {
    /// What a quick turn leaves undone, of 255.
    pub turn: i16,
    /// What more a turn leaves that began while the dot was on its way.
    pub rushed: i16,
    /// The most that builds up on a dot.
    pub most: i16,
    /// What a grey update keeps of it, in hundredths.
    pub grey_keeps: i16,
    /// What a top-up ([`Mode::TopUp`]) keeps of it, in hundredths.
    pub top_up_keeps: i16,
}

impl Default for Weights {
    /// On the careful side of a common panel.
    fn default() -> Weights {
        Weights {
            turn: 12,
            rushed: 6,
            most: 72,
            grey_keeps: 30,
            top_up_keeps: 40,
        }
    }
}

/// The shadows foreseen on a picture of `w` by `h` dots.
#[derive(Clone, Debug)]
pub struct Ghost {
    w: usize,
    h: usize,
    /// What each dot is off: above 0 too dark, below too light.
    off: Vec<i8>,
    /// When each was last turned in a quick mode: in steps of 4 ms, cut to sixteen bits
    /// (0: never, or too long ago to matter).
    at: Vec<u16>,
    weights: Weights,
}

/// A time as the dots keep it: never 0.
fn stamp(now_ms: u64) -> u16 {
    ((now_ms / 4) as u16).max(1)
}

/// Whether a dot stamped `at` was turned less than `turn_ms` before `now_ms`. (The
/// stamps come round every four minutes: a dot not touched for exactly that long may
/// be taken for one just turned, once.)
fn on_its_way(at: u16, now_ms: u64, turn_ms: u64) -> bool {
    at != 0 && (stamp(now_ms).wrapping_sub(at) as u64) * 4 < turn_ms
}

impl Ghost {
    pub fn new(w: usize, h: usize, weights: Weights) -> Ghost {
        Ghost {
            w,
            h,
            off: vec![0; w * h],
            at: vec![0; w * h],
            weights: Weights {
                most: weights.most.clamp(0, 127),
                ..weights
            },
        }
    }

    pub fn weights(&self) -> Weights {
        self.weights
    }

    /// A rectangle of the picture went to the panel in `mode` at `now_ms`: `old` is what
    /// the panel had there and `new` what it was given (both of the picture's width, row
    /// after row from the picture's first dot). `turn_ms` is how long the mode takes to
    /// turn a dot: one turned again sooner was still on its way.
    pub fn sent(&mut self, r: Rect, old: &[u8], new: &[u8], mode: Mode, now_ms: u64, turn_ms: u64) {
        let (w, x0, y0) = (self.w, r.x.max(0) as usize, r.y.max(0) as usize);
        for y in y0..(r.bottom().max(0) as usize).min(self.h) {
            for x in x0..(r.right().max(0) as usize).min(self.w) {
                let i = y * w + x;
                self.dot(i, old[i], new[i], mode, now_ms, turn_ms);
            }
        }
    }

    /// As [`sent`](Self::sent), with what the panel had of the rectangle given by itself
    /// (`was`: the rectangle's dots, row after row) and what it has now in `now` (of the
    /// picture's width).
    pub fn moved(
        &mut self,
        r: Rect,
        was: &[u8],
        now: &[u8],
        mode: Mode,
        now_ms: u64,
        turn_ms: u64,
    ) {
        let (rw, x0, y0) = (r.w as usize, r.x.max(0) as usize, r.y.max(0) as usize);
        for y in y0..(r.bottom().max(0) as usize).min(self.h) {
            for x in x0..(r.right().max(0) as usize).min(self.w) {
                let i = y * self.w + x;
                self.dot(
                    i,
                    was[(y - y0) * rw + (x - x0)],
                    now[i],
                    mode,
                    now_ms,
                    turn_ms,
                );
            }
        }
    }

    /// As [`sent`](Self::sent), for part of one row: the dots from `x` on in row `y`,
    /// as the panel had them (`old`) and as it has them now (`new`). A row in which
    /// nothing changed costs one comparison in the modes that drive only what changes.
    #[allow(clippy::too_many_arguments)]
    pub fn row(
        &mut self,
        x: usize,
        y: usize,
        old: &[u8],
        new: &[u8],
        mode: Mode,
        now_ms: u64,
        turn_ms: u64,
    ) {
        if y >= self.h {
            return;
        }
        let n = old.len().min(new.len()).min(self.w.saturating_sub(x));
        let all = matches!(mode, Mode::Grey | Mode::Flash | Mode::TopUp);
        if !all && old[..n] == new[..n] {
            return;
        }
        let at = y * self.w + x;
        if all {
            // A grey update and a top-up change only what is off already.
            if mode != Mode::Flash && self.off[at..at + n].iter().all(|o| *o == 0) {
                return;
            }
            for k in 0..n {
                self.dot(at + k, old[k], new[k], mode, now_ms, turn_ms);
            }
            return;
        }
        // The modes of few levels: only the dots that change, as `dot` counts them.
        let Weights {
            turn, rushed, most, ..
        } = self.weights;
        let now = stamp(now_ms);
        let (off, last) = (&mut self.off[at..at + n], &mut self.at[at..at + n]);
        for k in 0..n {
            if old[k] == new[k] {
                continue;
            }
            let hurried = last[k] != 0 && (now.wrapping_sub(last[k]) as u64) * 4 < turn_ms;
            let left = if hurried { turn + rushed } else { turn };
            last[k] = now;
            let was = off[k] as i16;
            off[k] = (if new[k] > old[k] {
                was - left
            } else {
                was + left
            })
            .clamp(-most, most) as i8;
        }
    }

    fn dot(&mut self, i: usize, old: u8, new: u8, mode: Mode, now_ms: u64, turn_ms: u64) {
        let Weights {
            turn,
            rushed,
            most,
            grey_keeps,
            top_up_keeps,
        } = self.weights;
        let off = self.off[i] as i16;
        self.off[i] = match mode {
            Mode::Flash => 0,
            Mode::Grey => off * grey_keeps / 100,
            // A top-up drives only a dot that is as it was, and has arrived.
            Mode::TopUp if new != old || on_its_way(self.at[i], now_ms, turn_ms) => return,
            Mode::TopUp => off * top_up_keeps / 100,
            // The modes of few levels move a dot only where it changes.
            _ if new == old => return,
            _ => {
                let left = turn
                    + if on_its_way(self.at[i], now_ms, turn_ms) {
                        rushed
                    } else {
                        0
                    };
                self.at[i] = stamp(now_ms);
                (if new > old { off - left } else { off + left }).clamp(-most, most)
            }
        } as i8;
    }

    /// What is foreseen on a rectangle: the sum of what its dots are off, of 255 each.
    pub fn on(&self, r: Rect) -> u64 {
        self.sum(r, None)
    }

    /// The same as it would be seen on `picture` (of the picture's width): a dot counts
    /// twice where the dots beside and below it are as it is, for there a shadow shows.
    pub fn seen(&self, r: Rect, picture: &[u8]) -> u64 {
        self.sum(r, Some(picture))
    }

    fn sum(&self, r: Rect, picture: Option<&[u8]>) -> u64 {
        let mut sum = 0u64;
        for y in r.y.max(0) as usize..(r.bottom().max(0) as usize).min(self.h) {
            let row = y * self.w;
            for x in r.x.max(0) as usize..(r.right().max(0) as usize).min(self.w) {
                let off = self.off[row + x].unsigned_abs() as u64;
                if off == 0 {
                    continue;
                }
                let flat = picture.is_some_and(|p| {
                    let v = p[row + x];
                    (x + 1 >= self.w || p[row + x + 1] == v)
                        && (y + 1 >= self.h || p[row + self.w + x] == v)
                });
                sum += if flat { 2 * off } else { off };
            }
        }
        sum
    }

    /// Nothing is foreseen any more (the whole screen was flashed).
    pub fn clear(&mut self) {
        self.off.fill(0);
        self.at.fill(0);
    }
}

/// The weights, of those tried, that best foretell what was measured: `foretold(weights)`
/// gives what a [`Ghost`] with those weights says for each place measured, and `measured`
/// what was found there (both sums as [`Ghost::on`] gives them). The least sum of squared
/// differences wins; of equals, the more careful (larger) weights.
pub fn fit(measured: &[u64], mut foretold: impl FnMut(Weights) -> Vec<u64>) -> Weights {
    let mut best: Option<(u128, Weights)> = None;
    for turn in [4, 6, 8, 10, 12, 14, 16, 20] {
        for rushed in [0, 4, 8] {
            for most in [turn * 3, turn * 6, turn * 9] {
                for grey_keeps in [10, 25, 40] {
                    let w = Weights {
                        turn,
                        rushed,
                        most: most.min(127),
                        grey_keeps,
                        ..Weights::default()
                    };
                    let said = foretold(w);
                    let miss: u128 = measured
                        .iter()
                        .zip(&said)
                        .map(|(m, s)| (m.abs_diff(*s) as u128).pow(2))
                        .sum();
                    if best.is_none_or(|(b, _)| miss <= b) {
                        best = Some((miss, w));
                    }
                }
            }
        }
    }
    best.map(|b| b.1).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Rect = Rect::new(0, 0, 8, 4);

    #[test]
    fn turns_one_way_add_up_turns_back_cancel_and_cleaning_takes_it_away() {
        let w = Weights {
            turn: 10,
            rushed: 5,
            most: 25,
            grey_keeps: 20,
            top_up_keeps: 50,
        };
        let mut g = Ghost::new(8, 4, w);
        let (white, mut black) = (vec![255u8; 32], vec![255u8; 32]);
        black[..8].fill(0);
        // Eight dots to black: each is left a little short.
        g.sent(ALL, &white, &black, Mode::Quick, 1000, 120);
        assert_eq!((g.on(ALL), g.on(Rect::new(0, 1, 8, 3))), (80, 0));
        // And back, when they have arrived: it cancels.
        g.sent(ALL, &black, &white, Mode::Direct, 3000, 60);
        assert_eq!(g.on(ALL), 0);
        // Turned again on their way, they are left more; a dot that stays is not driven.
        g.sent(ALL, &white, &black, Mode::Quick, 5000, 120);
        g.sent(ALL, &black, &white, Mode::Quick, 5050, 120);
        g.sent(ALL, &white, &black, Mode::Quick, 5100, 120);
        g.sent(ALL, &black, &black, Mode::Quick, 5150, 120);
        assert_eq!(g.on(ALL), 8 * 10, "10 - 15 + 15");
        // One way again and again: no more than the most.
        for k in 0..3 {
            g.sent(ALL, &white, &black, Mode::Quick, 9000 + k * 1000, 120);
        }
        assert_eq!(g.on(ALL), 8 * 25);
        // On a flat picture it shows twice as much as in a busy one.
        let busy: Vec<u8> = (0..32).map(|i| (i % 2) as u8 * 255).collect();
        // (The last dot of a row has no dot beside it to differ from.)
        assert_eq!((g.seen(ALL, &[0; 32]), g.seen(ALL, &busy)), (400, 225));
        // A grey update keeps a fifth, a flash nothing.
        g.sent(ALL, &black, &black, Mode::Grey, 20000, 120);
        assert_eq!(g.on(ALL), 8 * 5);
        g.sent(
            Rect::new(0, 0, 4, 4),
            &black,
            &black,
            Mode::Flash,
            21000,
            120,
        );
        assert_eq!(g.on(ALL), 4 * 5);
        g.clear();
        assert_eq!(g.on(ALL), 0);
        // A top-up keeps half, of the dots that have arrived and are as they were.
        g.sent(ALL, &white, &black, Mode::Quick, 30000, 120);
        g.sent(ALL, &black, &black, Mode::TopUp, 30050, 120);
        assert_eq!(g.on(ALL), 80, "on their way: left alone");
        g.sent(ALL, &black, &white, Mode::TopUp, 31000, 120);
        assert_eq!(g.on(ALL), 80, "not as they were: left alone");
        g.sent(ALL, &black, &black, Mode::TopUp, 31000, 120);
        assert_eq!(g.on(ALL), 40);
    }
}
