//! Inkfiend's sender as it was (apps/inkfiend/src/pace.rs), for comparison.
pub const COLS: usize = 40;
pub const ROWS: usize = 25;
use std::collections::VecDeque;

/// The least time between two updates of the same tile (ms).
pub const TILE_GAP_MS: u64 = 120;
/// A change this big (percent of the tiles) is a new view: it goes out whole.
pub const BIG_PERCENT: usize = 30;
pub const MAX_IN_FLIGHT: usize = 32;
const FLIGHT_MS: u64 = 300;
const BACKOFF_MS: u64 = 80;
const BACKOFF_MOST_MS: u64 = 640;
/// The most rectangles one step sends.
const MAX_RECTS: usize = 6;

const N: usize = COLS * ROWS;

/// Tiles `col .. col + cols`, `row .. row + rows`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    pub col: usize,
    pub row: usize,
    pub cols: usize,
    pub rows: usize,
}

impl Cells {
    fn area(&self) -> usize {
        self.cols * self.rows
    }
    fn join(&self, o: &Cells) -> Cells {
        let (c0, r0) = (self.col.min(o.col), self.row.min(o.row));
        let (c1, r1) = (
            (self.col + self.cols).max(o.col + o.cols),
            (self.row + self.rows).max(o.row + o.rows),
        );
        Cells {
            col: c0,
            row: r0,
            cols: c1 - c0,
            rows: r1 - r0,
        }
    }
}

pub struct Sender {
    dirty: Vec<bool>,
    sent: Vec<Option<u64>>,
    /// Shown by a full redraw in greys: not yet sent in the quick mode.
    fresh: Vec<bool>,
    flight: VecDeque<u64>,
    paused_until: u64,
    backoff: u64,
    full_ms: Option<u64>,
    recovering: bool,
}

impl Default for Sender {
    fn default() -> Sender {
        Sender {
            dirty: vec![false; N],
            sent: vec![None; N],
            fresh: vec![true; N],
            flight: VecDeque::new(),
            paused_until: 0,
            backoff: 0,
            full_ms: None,
            recovering: false,
        }
    }
}

/// What goes out now: these tiles (to be drawn as dots first), and whether they leave a
/// full redraw's greys (sent in the mode that drives from them).
#[derive(Debug, PartialEq, Eq)]
pub struct Out {
    pub tiles: Vec<usize>,
    pub leave: bool,
}

impl Sender {
    pub fn mark(&mut self, i: usize) {
        self.dirty[i] = true;
    }

    /// The whole picture was drawn by other means.
    pub fn redrawn(&mut self) {
        *self = Sender::default();
    }

    pub fn at_rest(&self) -> bool {
        !self.dirty.contains(&true)
    }

    /// The panel took no more: these go again, after a pause.
    pub fn not_sent(&mut self, tiles: &[usize], now_ms: u64) {
        let again = self
            .full_ms
            .is_some_and(|t| now_ms.saturating_sub(t) < 1000);
        self.backoff = if again {
            (self.backoff * 2).min(BACKOFF_MOST_MS)
        } else {
            BACKOFF_MS
        };
        self.full_ms = Some(now_ms);
        self.recovering = true;
        self.paused_until = now_ms + self.backoff;
        self.flight.clear();
        self.flight
            .extend(std::iter::repeat_n(now_ms + FLIGHT_MS, MAX_IN_FLIGHT / 2));
        for &i in tiles {
            self.dirty[i] = true;
            self.sent[i] = None;
        }
    }

    /// The rectangles that `count` updates went out as (for the count in flight).
    pub fn flying(&mut self, count: usize, now_ms: u64) {
        self.flight
            .extend(std::iter::repeat_n(now_ms + FLIGHT_MS, count));
    }

    /// Room for this many more rectangles now.
    pub fn room(&mut self, now_ms: u64) -> usize {
        while self.flight.front().is_some_and(|t| *t <= now_ms) {
            self.flight.pop_front();
        }
        MAX_IN_FLIGHT.saturating_sub(self.flight.len())
    }

    /// Which tiles go to the panel at `now_ms`, if any. `drawing`: the game is still
    /// drawing a big change (its last look changed tiles); a new view waits for it a little.
    pub fn step(&mut self, now_ms: u64) -> Option<Out> {
        let ready = |i: usize, s: &Sender| {
            s.sent[i].is_none_or(|t| now_ms.saturating_sub(t) >= TILE_GAP_MS)
        };
        let dirty = self.dirty.iter().filter(|d| **d).count();
        if dirty == 0 || now_ms < self.paused_until || self.room(now_ms) < 2 {
            return None;
        }
        let all_ready = || (0..N).all(|i| !self.dirty[i] || ready(i, self));
        let mask: Vec<bool> = if self.recovering || dirty * 100 >= N * BIG_PERCENT {
            if !all_ready() {
                return None;
            }
            self.dirty.clone()
        } else {
            let mut mask = vec![false; N];
            for piece in pieces(&self.dirty) {
                if piece.iter().all(|&i| ready(i, self)) {
                    piece.iter().for_each(|&i| mask[i] = true);
                }
            }
            mask
        };
        if !mask.contains(&true) {
            return None;
        }
        // Tiles from a full redraw go first, apart, in the mode that drives from greys.
        let fresh: Vec<bool> = mask
            .iter()
            .zip(&self.fresh)
            .map(|(m, f)| *m && *f)
            .collect();
        let leave = fresh.contains(&true);
        let mask = if leave { fresh } else { mask };
        self.recovering = false;
        let mut tiles = Vec::new();
        for (i, m) in mask.iter().enumerate() {
            if *m {
                self.dirty[i] = false;
                self.fresh[i] = false;
                self.sent[i] = Some(now_ms);
                tiles.push(i);
            }
        }
        Some(Out { tiles, leave })
    }

    /// How many rectangles one step may send now.
    pub fn most_rects(&mut self, now_ms: u64) -> usize {
        MAX_RECTS.min(self.room(now_ms) / 2).max(1)
    }
}

/// The marked tiles in pieces that touch, at a side or a corner.
fn pieces(mask: &[bool]) -> Vec<Vec<usize>> {
    let mut seen = vec![false; mask.len()];
    let mut out = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut piece = vec![start];
        let mut k = 0;
        while k < piece.len() {
            let (col, row) = ((piece[k] % COLS) as i32, (piece[k] / COLS) as i32);
            k += 1;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (c, r) = (col + dx, row + dy);
                    if c < 0 || r < 0 || c >= COLS as i32 || r >= ROWS as i32 {
                        continue;
                    }
                    let j = r as usize * COLS + c as usize;
                    if mask[j] && !seen[j] {
                        seen[j] = true;
                        piece.push(j);
                    }
                }
            }
        }
        out.push(piece);
    }
    out
}

/// The marked tiles as rectangles that hold nothing else.
fn exact(mask: &[bool]) -> Vec<Cells> {
    let mut out: Vec<Cells> = Vec::new();
    for row in 0..ROWS {
        let mut col = 0;
        while col < COLS {
            if !mask[row * COLS + col] {
                col += 1;
                continue;
            }
            let start = col;
            while col < COLS && mask[row * COLS + col] {
                col += 1;
            }
            match out
                .iter_mut()
                .find(|c| c.col == start && c.cols == col - start && c.row + c.rows == row)
            {
                Some(c) => c.rows += 1,
                None => out.push(Cells {
                    col: start,
                    row,
                    cols: col - start,
                    rows: 1,
                }),
            }
        }
    }
    out
}

/// The tiles in at most `max` rectangles, which may take in others (the panel drives only
/// the dots that change).
pub fn rects(tiles: &[usize], max: usize) -> Vec<Cells> {
    let mut mask = vec![false; N];
    tiles.iter().for_each(|&i| mask[i] = true);
    let mut v = exact(&mask);
    while v.len() > max.max(1) {
        let mut best = (usize::MAX, 0, 1);
        for i in 0..v.len() {
            for j in i + 1..v.len() {
                let extra = v[i]
                    .join(&v[j])
                    .area()
                    .saturating_sub(v[i].area() + v[j].area());
                if extra < best.0 {
                    best = (extra, i, j);
                }
            }
        }
        let (_, i, j) = best;
        let joined = v[i].join(&v[j]);
        v.swap_remove(j);
        v[i] = joined;
    }
    v
}
