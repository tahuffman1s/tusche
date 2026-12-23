//! Inkboy's sender as it was (apps/inkboy/src/play.rs), for comparison.
use std::collections::VecDeque;
pub const COLS: usize = 20;
pub const ROWS: usize = 18;
/// The least time between two updates of the same tile (ms): what the quick mode takes to
/// show it whole.
const TILE_GAP_MS: u64 = 120;
/// A change this big (a share of the tiles, in percent) is a new screen: it goes out whole,
/// at once, rather than tile by tile as each is ready.
const BIG_PERCENT: usize = 35;
/// A new screen goes out once the picture has stood still for a look (the game finished
/// drawing it), or after this long (ms) if it keeps moving.
const BIG_HOLD_MS: u64 = 100;
/// The driver takes 64 updates in flight; stay well below, counting each for this long.
const MAX_IN_FLIGHT: usize = 32;
const FLIGHT_MS: u64 = 300;
/// When the panel takes no more (it is cold, or busy), nothing is sent for this long, then
/// twice as long each time it is still full, up to the most; then everything that waited
/// goes as one picture.
const BACKOFF_MS: u64 = 80;
const BACKOFF_MOST_MS: u64 = 640;
/// The most rectangles one step sends.
const MAX_RECTS: usize = 6;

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

/// What goes out now.
#[derive(Debug, PartialEq, Eq)]
pub struct Out {
    pub cells: Vec<Cells>,
    /// From a full redraw's greys: in the mode that drives from them.
    pub leave: bool,
}

/// Which tiles of the picture go to the panel when.
///
/// - **A small change goes out at once**: a tile that stood still (a button was pressed, a
///   cursor moved) is sent the moment it changes; one that keeps changing is sent again
///   only when the panel has shown it whole ([`TILE_GAP_MS`]). Changed tiles that touch
///   go out together, when all of them are ready: a character is never shown half moved.
/// - **A new screen goes out whole.** When much of the picture changes at once (a battle
///   begins, a menu opens, the screen flashes or scrolls) the tiles would otherwise go out
///   at different moments, each when it is ready, and the panel shows a patchwork of two
///   pictures for a while. Instead the whole change waits until every tile in it is ready
///   and the game has finished drawing (the picture stood still for a look, or
///   [`BIG_HOLD_MS`] passed), and goes out as one picture.
/// - **Never too many in flight**: the driver refuses more than 64 updates at once.
pub struct Sender {
    dirty: [bool; COLS * ROWS],
    sent: [Option<u64>; COLS * ROWS],
    /// Shown by a full redraw: not yet sent in the quick mode.
    fresh: [bool; COLS * ROWS],
    /// How many tiles the last look found changed.
    last_changes: usize,
    /// When a big change began to wait.
    big_since: Option<u64>,
    flight: VecDeque<u64>,
    /// The panel was full: nothing goes out before this (ms), how long that pause was, and
    /// when it was last full. `recovering`: nothing went out since.
    paused_until: u64,
    backoff: u64,
    full_ms: Option<u64>,
    recovering: bool,
}

impl Default for Sender {
    fn default() -> Sender {
        Sender {
            dirty: [false; COLS * ROWS],
            sent: [None; COLS * ROWS],
            fresh: [true; COLS * ROWS],
            last_changes: 0,
            big_since: None,
            flight: VecDeque::new(),
            paused_until: 0,
            backoff: 0,
            full_ms: None,
            recovering: false,
        }
    }
}

impl Sender {
    pub fn mark(&mut self, col: usize, row: usize) {
        self.dirty[row * COLS + col] = true;
    }

    /// A look at the picture found `changes` tiles changed.
    pub fn looked(&mut self, changes: usize, _now_ms: u64) {
        self.last_changes = changes;
    }

    /// The whole picture was drawn by other means.
    pub fn redrawn(&mut self) {
        *self = Sender::default();
    }

    pub fn at_rest(&self) -> bool {
        !self.dirty.contains(&true)
    }

    /// The panel took no more: these go again, after a pause, so as not to pile more onto
    /// a panel that is behind.
    pub fn not_sent(&mut self, cells: &[Cells], now_ms: u64) {
        // Full again soon after it was: a longer pause.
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
        // What went out before the panel was full counts as in flight a while yet.
        self.flight.clear();
        self.flight
            .extend(std::iter::repeat_n(now_ms + FLIGHT_MS, MAX_IN_FLIGHT / 2));
        for c in cells {
            for row in c.row..c.row + c.rows {
                for col in c.col..c.col + c.cols {
                    self.dirty[row * COLS + col] = true;
                    self.sent[row * COLS + col] = None;
                }
            }
        }
    }

    /// What goes to the panel at `now_ms`, if anything.
    pub fn step(&mut self, now_ms: u64) -> Option<Out> {
        while self.flight.front().is_some_and(|t| *t <= now_ms) {
            self.flight.pop_front();
        }
        let ready = |i: usize, s: &Sender| {
            s.sent[i].is_none_or(|t| now_ms.saturating_sub(t) >= TILE_GAP_MS)
        };
        let dirty = self.dirty.iter().filter(|d| **d).count();
        if dirty == 0 {
            self.big_since = None;
            return None;
        }
        if now_ms < self.paused_until {
            return None;
        }
        // Coming back after the panel was full: all that waited, as one picture.
        let recovering = self.recovering;
        let room = MAX_IN_FLIGHT.saturating_sub(self.flight.len());
        if room < 2 {
            return None;
        }
        let mask: Vec<bool> = if recovering {
            if !(0..COLS * ROWS).all(|i| !self.dirty[i] || ready(i, self)) {
                return None;
            }
            self.dirty.to_vec()
        } else if dirty * 100 >= COLS * ROWS * BIG_PERCENT {
            // A new screen: all of it together, when all of it is ready.
            let since = *self.big_since.get_or_insert(now_ms);
            let all_ready = (0..COLS * ROWS).all(|i| !self.dirty[i] || ready(i, self));
            let drawn = self.last_changes == 0 || now_ms.saturating_sub(since) >= BIG_HOLD_MS;
            if !(all_ready && drawn) {
                return None;
            }
            self.big_since = None;
            self.dirty.to_vec()
        } else {
            self.big_since = None;
            // A thing that moves (a character) covers more than one tile: the changed tiles
            // that touch go out together, when all of them are ready, so that it is never
            // shown half here and half there.
            let mut mask = vec![false; COLS * ROWS];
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
        let most = if recovering {
            1
        } else {
            MAX_RECTS.min(room / 2).max(1)
        };
        let cells = merge(&mask, most);
        self.recovering = false;
        for (i, m) in mask.iter().enumerate() {
            if *m {
                self.dirty[i] = false;
                self.fresh[i] = false;
                self.sent[i] = Some(now_ms);
            }
        }
        self.flight
            .extend(std::iter::repeat_n(now_ms + FLIGHT_MS, cells.len()));
        Some(Out { cells, leave })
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

/// The marked tiles as rectangles that hold nothing else: runs of a row, joined with the
/// same run in the rows below.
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

/// The marked tiles in at most `max` rectangles, which may take in unmarked tiles (the
/// panel drives only the pixels that change): the two whose joining adds the least are
/// joined until they are few enough.
fn merge(mask: &[bool], max: usize) -> Vec<Cells> {
    let mut v = exact(mask);
    while v.len() > max {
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
