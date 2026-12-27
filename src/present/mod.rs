//! A picture kept on the panel: the loop every moving program runs.
//!
//! A [`Presenter`] joins the other parts. It is told which tiles of the picture changed,
//! and at every [`flush`](Presenter::flush) it asks its [`Sender`] what is due, has those
//! tiles drawn, gathers them into rectangles, gives them to the [`Panel`], and deals with
//! the answer:
//!
//! - **A tile that is as the panel has it is not sent.** The presenter keeps what the
//!   panel was last given. A tile that changed and changed back before it was due, or
//!   whose greys moved without a dot turning, costs nothing.
//! - **What the panel refuses is owed.** When the panel is full the tiles are sent again
//!   after the sender's pause, as one picture.
//! - **Tiles that leave the greys** go in the mode that drives from greys
//!   ([`Mode::Mono`]), the rest in the quickest ([`Mode::Quick`]).
//! - **Direct where the panel can** ([`Options::direct`], on by default). The panel is
//!   asked at every flush whether it has [`Mode::Direct`] now; while it does, what moves
//!   goes direct, and quick again when it does not. That mode drives from greys too, so
//!   what leaves them goes direct with the rest: a picture that was at rest in greys
//!   answers as quickly as one that moves. The program does nothing for it.
//! - **When the picture has come to rest** (with [`Options::rest`]) what was shown quick
//!   is shown once more in the panel's greys, which takes the quick mode's shadows away;
//!   the program may draw those tiles again in real greys for it ([`Pass::Clean`]). The
//!   picture is at rest when nothing of it has gone to the panel for a while, however
//!   often it is drawn again. A panel whose grey mode drives only the dots that change
//!   ([`Panel::cleans_unchanged`]) is not sent what has not changed.
//!
//! - **A top-up where the panel has one** (with [`Options::top_up`]): a tile whose dots
//!   have arrived and on which a shadow is foreseen is driven a little further
//!   ([`Mode::TopUp`]), while the rest of the picture goes on moving: in the same call
//!   as what goes out quick, so it costs no call of its own. With [`TopUp::moving`] a
//!   tile that keeps changing is topped up too, for the dots of it that have arrived.
//!   What a top-up drives is paid back by the dot's next turn, which takes as much
//!   longer; see `docs/top-up.md` for what a driver must do for the mode.
//!
//! # Sixty looks a second, and dot by dot
//!
//! A tile is the least that is sent, but a panel drives every dot by itself: it starts a
//! dot that is idle on its next frame, whatever the dots beside it are doing. So a
//! picture can be looked at and sent far more often than a dot takes to turn
//! ([`Pace::looks`]), and there are two ways to do it:
//!
//! - **Tile by tile** (as ever): a tile goes out at every look. A dot that is asked to
//!   turn again on its way is turned round where it is, if the panel can do that. This
//!   keeps the panel closest to the picture, and is the way to take where it works.
//! - **Dot by dot** ([`Options::per_dot`]): the presenter remembers for every dot when it
//!   will have finished turning, and gives the panel a tile with only the dots that are
//!   free changed; a dot on its way keeps what it was given and follows when it has
//!   arrived. No dot is ever turned round, so every turn is a whole one. It is for a
//!   panel or a driver that cannot turn a dot round (there, an update that touches a
//!   dot on its way has to wait for it). What moves leaves a longer trail this way.
//!
//! - **By its speed** ([`Options::by_speed`]): tile by tile, but a tile is held back when
//!   too many of the dots it would turn are still on their way. Where the picture moves
//!   gently (an edge that comes to new dots at every look) nothing is on its way and the
//!   tile goes out at every look; where it moves fast, the tile waits and then goes as a
//!   whole picture, instead of as a blur of dots turned round.
//!
//! `examples/sixty.rs` films both beside the steady pace on the simulated panel and
//! measures how far each is from the picture: with dots that can be turned round, tile
//! by tile at sixty looks is the closest (about a quarter less wrong than a tile every
//! 0.12 s), and dot by dot is no closer than the steady pace. Nothing makes a dot turn
//! faster: what moves quickly is a blur at sixty looks either way.
//!
//! ```
//! use tusche::{present::{Options, Pass, Presenter}, Pace, Recorder, Rect, Canvas, Ink};
//! let mut canvas = Canvas::new(400, 300);
//! canvas.set_tiles(Rect::new(0, 0, 400, 300), 20);
//! let mut panel = Recorder::default();
//! let mut show = Presenter::new(Rect::new(0, 0, 400, 300), 20, Pace::default(), Options::default());
//!
//! // At every look: draw, then send what is due.
//! canvas.disc(100, 100, 30, Ink::White);
//! show.flush_canvas(0, &mut panel, &mut canvas);
//! assert_eq!(panel.calls.len(), 1);
//! // The same picture again: nothing to send.
//! canvas.disc(100, 100, 30, Ink::White);
//! show.flush_canvas(40, &mut panel, &mut canvas);
//! assert_eq!(panel.calls.len(), 1);
//! ```

#[allow(unused_imports)]
use crate::prelude::*;

mod dots;
mod options;
mod rest;
#[cfg(test)]
mod tests;
mod top;

pub use options::{BySpeed, Flush, Foresee, Options, Pass, Rest, Stats, TopUp};

use crate::canvas::Canvas;
use crate::pace::{Out, Pace, Sender};
use crate::panel::{Frame, Mode, Panel, Rect, Refused, Update};
use crate::tiles::{self, Cells, Grid};

/// Room a flush works in, kept between flushes: once it has grown to the picture a
/// flush asks for no memory.
#[derive(Default)]
struct Bufs {
    step: Out,
    updates: Vec<Update>,
    /// A top-up: its tiles, rectangles and updates, and the tiles that go out quick in
    /// the same call.
    tops: Vec<usize>,
    top_cells: Vec<Cells>,
    top_updates: Vec<Update>,
    going: Vec<bool>,
    sent: Vec<usize>,
    later: Vec<usize>,
    new: Vec<usize>,
    cells: Vec<Cells>,
    tiles: Vec<usize>,
    seen: Vec<u32>,
    scratch: tiles::Scratch,
}

/// What a tile's dots are counted against for the shadows foreseen.
enum Given<'a> {
    /// The screen.
    Screen(&'a [u8]),
    /// The screen as the panel is given it, dot by dot.
    Out,
    /// What the panel has: nothing changes.
    Same,
}

pub struct Presenter {
    sender: Sender,
    area: Rect,
    tile: usize,
    grid: Grid,
    opts: Options,
    /// The picture's area as the panel was last given it.
    shown: Vec<u8>,
    /// Tiles shown quick since they were last shown in greys, and how often.
    rough: Vec<bool>,
    wear: Vec<u16>,
    /// When each tile last went to the panel (ms).
    sent_ms: Vec<u64>,
    /// The shadows foreseen ([`Rest::foresee`]), made when first needed.
    ghost: Option<crate::ghost::Ghost>,
    /// When a tile last went to the panel in a quick mode (ms): the picture has stood
    /// still since. (A tile that was marked and found as the panel has it is no change.)
    changed_ms: u64,
    /// The panel's grey mode drives only the dots that change (as of the last clean-up).
    lazy_grey: bool,
    /// The last flush that sent anything went direct.
    direct: bool,
    /// The panel refused a clean-up: not again before this (ms).
    rest_after: u64,
    /// Tiles sent quick and not yet looked at for a top-up, and the same for a top-up
    /// the panel refused.
    short: Vec<bool>,
    top_after: u64,
    /// When each tile was last looked at for a top-up while it moved (ms).
    looked_ms: Vec<u64>,
    /// Dot by dot: when each dot of the area will have turned (ms, its low sixteen
    /// bits), when the last dot of each tile will have (a tile past that has no dot on
    /// its way, whatever its dots say), the longest a dot was ever given, and the whole
    /// screen as the panel is given it (the picture's area as in `shown`). A dot of a
    /// tile that has had dots on their way for 65 seconds without a pause, and was not
    /// turned itself in exactly that time, may be taken for one on its way, once.
    busy: Vec<u16>,
    tile_busy: Vec<u64>,
    span: u16,
    out: Vec<u8>,
    bufs: Bufs,
    damage: Vec<usize>,
    /// What is given to the panel is cut to this (of the screen), if set.
    clip: Option<Rect>,
    stats: Stats,
}

impl Presenter {
    /// A presenter for the picture in `area` of the screen, cut into tiles of `tile` by
    /// `tile` dots (the area is cut to whole tiles). The panel is taken to show the
    /// picture already, in greys, all black: say otherwise with
    /// [`redrawn`](Self::redrawn).
    pub fn new(area: Rect, tile: u32, pace: Pace, opts: Options) -> Presenter {
        let tile = tile.max(1) as usize;
        let grid = Grid::new(area.w as usize / tile, area.h as usize / tile);
        let area = Rect::new(
            area.x,
            area.y,
            (grid.cols * tile) as u32,
            (grid.rows * tile) as u32,
        );
        Presenter {
            sender: Sender::new(grid, pace),
            area,
            tile,
            grid,
            opts,
            shown: vec![0; area.w as usize * area.h as usize],
            rough: vec![false; grid.len()],
            wear: vec![0; grid.len()],
            sent_ms: vec![0; grid.len()],
            ghost: None,
            changed_ms: 0,
            lazy_grey: false,
            direct: false,
            rest_after: 0,
            short: vec![false; grid.len()],
            top_after: 0,
            looked_ms: vec![0; grid.len()],
            busy: Vec::new(),
            tile_busy: Vec::new(),
            span: 0,
            out: Vec::new(),
            bufs: Bufs::default(),
            damage: Vec::new(),
            clip: None,
            stats: Stats::default(),
        }
    }

    pub fn grid(&self) -> Grid {
        self.grid
    }

    /// The picture's area on the screen: whole tiles.
    pub fn area(&self) -> Rect {
        self.area
    }

    /// Where tile `i` is on the screen.
    pub fn tile_rect(&self, i: usize) -> Rect {
        self.cells_rect(&Cells::one(i, self.grid))
    }

    fn clipped(&self, r: Rect) -> Rect {
        self.clip.map_or(r, |c| r.intersect(&c))
    }

    fn cells_rect(&self, c: &Cells) -> Rect {
        let t = self.tile;
        Rect::new(
            self.area.x + (c.col * t) as i32,
            self.area.y + (c.row * t) as i32,
            (c.cols * t) as u32,
            (c.rows * t) as u32,
        )
    }

    /// Cut what is given to the panel to `clip` (of the screen): for a picture that
    /// does not fill its tiles. A tile is still drawn and kept whole.
    pub fn set_clip(&mut self, clip: Option<Rect>) {
        self.clip = clip;
    }

    /// Another pace from now on; what waits, what is in flight and what the panel has
    /// is kept. For a panel whose times have changed: it is slower when it is cold, so a
    /// program that runs long asks its driver now and then and gives the presenter the
    /// pace of the new [`Profile`](crate::Profile).
    pub fn set_pace(&mut self, pace: Pace) {
        self.sender.set_pace(pace);
    }

    /// How it presents now.
    pub fn options(&self) -> Options {
        self.opts
    }

    /// Another way of presenting from now on; what waits and what the panel has is kept.
    pub fn set_options(&mut self, opts: Options) {
        self.opts = opts;
    }

    /// Whether the panel has tile `i` as the screen `pixels` has it.
    /// Whether what moves goes direct ([`Options::direct`]): as of the last flush that
    /// had something due.
    pub fn is_direct(&self) -> bool {
        self.direct
    }

    pub fn is_shown(&self, i: usize, pixels: &[u8], stride: usize) -> bool {
        self.differs(i, pixels, stride) == 0
    }

    /// Tile `i` went to the panel by other means, as the screen `pixels` has it.
    pub fn sent(&mut self, i: usize, pixels: &[u8], stride: usize) {
        self.keep(i, pixels, stride);
        if !self.out.is_empty() {
            self.land(i, stride, false);
        }
    }

    /// The sender, for its pace and what waits.
    pub fn sender(&mut self) -> &mut Sender {
        &mut self.sender
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// The counts so far, which start again from nothing.
    pub fn take_stats(&mut self) -> Stats {
        core::mem::take(&mut self.stats)
    }

    /// Tile `i` of the picture changed.
    pub fn mark(&mut self, i: usize) {
        self.sender.mark(i);
    }

    /// The picture changed somewhere in `r` (of the screen).
    pub fn mark_rect(&mut self, r: Rect) {
        let r = r.intersect(&self.area);
        if r.is_empty() {
            return;
        }
        let t = self.tile as i32;
        for row in (r.y - self.area.y) / t..=(r.bottom() - 1 - self.area.y) / t {
            for col in (r.x - self.area.x) / t..=(r.right() - 1 - self.area.x) / t {
                self.mark(row as usize * self.grid.cols + col as usize);
            }
        }
    }

    /// A look at the picture found `changes` tiles changed (for [`Pace::settle_ms`]).
    pub fn looked(&mut self, changes: usize) {
        self.sender.looked(changes);
    }

    /// Nothing waits to go to the panel (a clean-up at rest may still come).
    pub fn at_rest(&self) -> bool {
        self.sender.at_rest()
    }

    /// The whole screen went to the panel by other means, in greys (a full redraw):
    /// `frame` is what the panel has now.
    pub fn redrawn(&mut self, frame: &Frame) {
        self.sender.redrawn();
        self.rough.fill(false);
        self.short.fill(false);
        self.wear.fill(0);
        if let Some(g) = &mut self.ghost {
            g.clear();
        }
        self.busy.clear();
        self.out.clear();
        let (w, a) = (self.area.w as usize, self.area);
        for row in 0..a.h as usize {
            let o = (a.y as usize + row) * frame.width + a.x as usize;
            self.shown[row * w..(row + 1) * w].copy_from_slice(&frame.pixels[o..o + w]);
        }
    }

    /// As [`redrawn`](Self::redrawn), for a screen that went out in black and white: no
    /// tile has greys to leave.
    pub fn redrawn_quick(&mut self, frame: &Frame) {
        self.redrawn(frame);
        self.sender.settled();
    }

    /// Whether tile `i` of the screen is other than the panel has it; how many dots.
    fn differs(&self, i: usize, pixels: &[u8], stride: usize) -> usize {
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        let mut dots = 0;
        for row in y..y + t {
            let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
            let (new, old) = (&pixels[o..o + t], &self.shown[row * w + x..row * w + x + t]);
            if new != old {
                dots += new.iter().zip(old).filter(|(a, b)| a != b).count();
            }
        }
        dots
    }

    /// The panel has tile `i` as the screen has it.
    /// The shadows foreseen on tile `i`, as they would be seen on the picture the panel
    /// has: what its dots are off on average, in hundredths of a 255th (0 without
    /// [`Rest::foresee`]).
    pub fn foreseen(&self, i: usize) -> u32 {
        let Some(g) = &self.ghost else { return 0 };
        let t = self.tile;
        let r = Rect::new(
            (i % self.grid.cols * t) as i32,
            (i / self.grid.cols * t) as i32,
            t as u32,
            t as u32,
        );
        (g.seen(r, &self.shown) * 100 / (t * t) as u64) as u32
    }

    /// As [`foreseen`](Self::foreseen), of the dots a top-up would drive now: those that
    /// have arrived and were not topped up since they turned.
    fn ripe(&self, i: usize, now_ms: u64, turn_ms: u64) -> u32 {
        let Some(g) = &self.ghost else { return 0 };
        let t = self.tile;
        let r = Rect::new(
            (i % self.grid.cols * t) as i32,
            (i / self.grid.cols * t) as i32,
            t as u32,
            t as u32,
        );
        (g.ripe(r, &self.shown, now_ms, turn_ms) * 100 / (t * t) as u64) as u32
    }

    /// The shadows foreseen, dot by dot, in the picture's own dots (none without
    /// [`Rest::foresee`], or before anything was sent).
    pub fn ghost(&self) -> Option<&crate::ghost::Ghost> {
        self.ghost.as_ref()
    }

    /// The weights the shadows are foreseen by and how long a quick turn takes, where
    /// they are foreseen at all: for cleaning ([`Rest::foresee`]) or for topping up.
    fn foresight(&self) -> Option<(crate::ghost::Weights, u64)> {
        (self.opts.rest.and_then(|r| r.foresee))
            .map(|f| (f.weights, f.turn_ms))
            .or(self.opts.top_up.map(|t| (t.weights, t.turn_ms)))
    }

    /// Tile `i` goes to the panel in `mode`, as `given` has it: the ghost counts what
    /// its dots are turned. Before the tile is kept as the panel has it.
    fn count(&mut self, i: usize, given: Given, stride: usize, mode: Mode, now_ms: u64) {
        let Some((weights, turn_ms)) = self.foresight() else {
            return;
        };
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        let turn_ms = if self.direct {
            self.direct_of(turn_ms)
        } else {
            turn_ms
        };
        let h = self.shown.len() / w.max(1);
        let ghost = self
            .ghost
            .get_or_insert_with(|| crate::ghost::Ghost::new(w, h, weights));
        ghost.set_lazy_grey(self.lazy_grey);
        ghost.set_top_up_ms(self.opts.top_up.map_or(0, |t| t.takes_ms));
        for row in y..y + t {
            let old = &self.shown[row * w + x..row * w + x + t];
            let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
            let new = match given {
                Given::Screen(pixels) => &pixels[o..o + t],
                Given::Out => &self.out[o..o + t],
                Given::Same => old,
            };
            ghost.row(x, row, old, new, mode, now_ms, turn_ms);
        }
    }

    fn keep(&mut self, i: usize, pixels: &[u8], stride: usize) {
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        for row in y..y + t {
            let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
            self.shown[row * w + x..row * w + x + t].copy_from_slice(&pixels[o..o + t]);
        }
    }

    /// Send what is due at `now_ms`. `pixels` is the whole screen (`stride` across);
    /// `draw` is asked to draw each tile that is due into it (tile, where it is on the
    /// screen, what for, the screen) and may do nothing when the screen is drawn already.
    pub fn flush<P: Panel>(
        &mut self,
        now_ms: u64,
        panel: &mut P,
        pixels: &mut [u8],
        stride: usize,
        draw: impl FnMut(usize, Rect, Pass, &mut [u8]),
    ) -> Flush {
        let mut b = core::mem::take(&mut self.bufs);
        let flush = self.send(now_ms, panel, pixels, stride, draw, &mut b);
        // A top-up goes with what is sent quick, in the same call; by itself when
        // nothing is.
        if !matches!(flush, Flush::Full | Flush::Failed | Flush::Sent { .. }) {
            b.sent.clear();
            self.top_plan(now_ms, panel, pixels, stride, 0, &mut b);
            if !b.top_updates.is_empty() {
                let frame = Frame {
                    pixels: if self.out.len() == pixels.len() {
                        &self.out
                    } else {
                        pixels
                    },
                    width: stride,
                    height: pixels.len() / stride.max(1),
                };
                match panel.present(&frame, &b.top_updates) {
                    Ok(()) => {
                        self.top_done(now_ms, pixels, stride, &mut b);
                        self.stats.presents += 1;
                        self.stats.updates += b.top_updates.len() as u64;
                    }
                    Err(why) => {
                        self.refused(why);
                        self.top_back(now_ms, &mut b);
                    }
                }
            }
        }
        self.bufs = b;
        flush
    }

    /// What a direct turn takes, of a quick one that takes `ms`.
    fn direct_of(&self, ms: u64) -> u64 {
        ms * self.opts.direct_percent.min(100) as u64 / 100
    }

    /// The panel refused a call: counted, and what the flush says of it.
    fn refused(&mut self, why: Refused) -> Flush {
        self.stats.refused += 1;
        match why {
            Refused::Full => Flush::Full,
            // Whatever else a panel may come to say is not "the same again in a moment".
            _ => {
                self.stats.failed += 1;
                Flush::Failed
            }
        }
    }

    fn send<P: Panel>(
        &mut self,
        now_ms: u64,
        panel: &mut P,
        pixels: &mut [u8],
        stride: usize,
        mut draw: impl FnMut(usize, Rect, Pass, &mut [u8]),
        b: &mut Bufs,
    ) -> Flush {
        if !self.sender.step_into(now_ms, &mut b.step) {
            return self.rest(now_ms, panel, pixels, stride, draw, b);
        }
        // Dot by dot or by its speed: how long a dot takes, and the share of dots on
        // their way a tile may go with (by its speed only).
        // Direct while the panel has it, quick when it has not: asked every time.
        let direct =
            self.opts.direct && self.opts.quick == Mode::Quick && panel.supports(Mode::Direct);
        self.direct = direct;
        let quick = if direct {
            Mode::Direct
        } else {
            self.opts.quick
        };
        let whole = self.opts.by_speed.map(|b| b.turn_percent);
        let dot_ms = self
            .opts
            .by_speed
            .map(|b| b.dot_ms)
            .or(self.opts.per_dot)
            .map(|ms| (if direct { self.direct_of(ms) } else { ms }).min(60_000));
        if dot_ms.is_some() && self.out.len() != pixels.len() {
            // The screen as the panel is given it: the picture's area as the panel has it.
            self.out = pixels.to_vec();
            self.busy = vec![0; self.shown.len()];
            self.tile_busy = vec![0; self.grid.len()];
            let (w, a) = (self.area.w as usize, self.area);
            for row in 0..a.h as usize {
                let o = (a.y as usize + row) * stride + a.x as usize;
                self.out[o..o + w].copy_from_slice(&self.shown[row * w..(row + 1) * w]);
            }
        }
        let Bufs {
            step,
            updates,
            sent,
            later,
            new,
            cells,
            scratch,
            ..
        } = &mut *b;
        updates.clear();
        sent.clear();
        // Dot by dot: tiles with dots that could not go yet.
        later.clear();
        let mut dots = 0;
        let mut most = None;
        // Those that leave the greys first: the quick mode would count their dots as shown
        // without driving them. The direct mode drives them, and quicker than the mode for
        // leaving: all go in it, as one picture.
        if direct {
            step.tiles.append(&mut step.leave);
            step.tiles.sort_unstable();
        }
        let leaving = if self.opts.quick == Mode::Quick {
            Mode::Mono
        } else {
            self.opts.quick
        };
        for (part, mode) in [(&step.leave, leaving), (&step.tiles, quick)] {
            new.clear();
            for &i in part {
                draw(i, self.tile_rect(i), Pass::Quick, pixels);
                let turned = match dot_ms {
                    Some(_) => {
                        let (go, wait) = self.stage(i, pixels, stride, now_ms, whole);
                        if wait > 0 {
                            later.push(i);
                        }
                        go
                    }
                    None => self.differs(i, pixels, stride),
                };
                if turned > 0 || (!self.opts.skip_unchanged && dot_ms.is_none()) {
                    dots += turned;
                    new.push(i);
                } else {
                    self.stats.skipped += 1;
                }
            }
            if new.is_empty() {
                continue;
            }
            let most = *most.get_or_insert_with(|| {
                if step.recovered && self.opts.whole_after_full {
                    1
                } else {
                    self.sender.most_rects(now_ms)
                }
            });
            tiles::rects_into(new, self.grid, most, self.opts.join, scratch, cells);
            updates.extend(cells.iter().map(|c| Update {
                rect: self.clipped(self.cells_rect(c)),
                mode,
            }));
            sent.append(new);
        }
        // What must wait is due again at the next look.
        b.later.iter().for_each(|&i| self.sender.mark(i));
        if b.sent.is_empty() {
            // Every tile that was due is as the panel has it: the picture stands still,
            // however often it is drawn again.
            return match self.rest(now_ms, panel, pixels, stride, &mut draw, b) {
                Flush::Idle => Flush::Unchanged,
                rested => rested,
            };
        }
        // What stands and was left short goes with it, in the same call.
        let quick_updates = b.updates.len();
        self.top_plan(now_ms, panel, pixels, stride, quick_updates, b);
        b.updates.extend_from_slice(&b.top_updates);
        let height = pixels.len() / stride.max(1);
        let given = match dot_ms {
            Some(_) => panel.present(
                &Frame {
                    pixels: &self.out,
                    width: stride,
                    height,
                },
                &b.updates,
            ),
            None => panel.present(
                &Frame {
                    pixels,
                    width: stride,
                    height,
                },
                &b.updates,
            ),
        };
        if let Err(why) = given {
            if dot_ms.is_some() {
                b.sent.iter().for_each(|&i| self.land(i, stride, false));
            }
            self.sender.not_sent(&b.sent, now_ms);
            self.top_back(now_ms, b);
            return self.refused(why);
        }
        self.sender.flying(quick_updates, now_ms);
        self.changed_ms = now_ms;
        for &i in b.sent.iter() {
            match dot_ms {
                Some(ms) => {
                    self.stamp(i, stride, now_ms, ms);
                    self.count(i, Given::Out, stride, quick, now_ms);
                    self.land(i, stride, true);
                }
                None => {
                    self.count(i, Given::Screen(pixels), stride, quick, now_ms);
                    self.keep(i, pixels, stride);
                }
            }
            self.sent_ms[i] = now_ms;
            self.rough[i] = true;
            self.short[i] = true;
            self.wear[i] = self.wear[i].saturating_add(1);
        }
        self.top_done(now_ms, pixels, stride, b);
        let (tiles, rects) = (b.sent.len(), b.updates.len());
        // A tile that stands is cleaned while the others move.
        if self.opts.rest.is_some_and(|r| r.each_tile) {
            self.rest(now_ms, panel, pixels, stride, &mut draw, b);
        }
        self.stats.presents += 1;
        self.stats.updates += rects as u64;
        self.stats.tiles += tiles as u64;
        self.stats.dots += dots as u64;
        Flush::Sent {
            tiles,
            updates: rects,
        }
    }

    /// Send what is due of a canvas whose tiles are this presenter's
    /// ([`Canvas::set_tiles`] with the same area and tile): the tiles it was drawn in
    /// since the last flush are marked first. What was drawn outside the tiles is left
    /// to the program (see [`Canvas::take_damage`]) and returned.
    pub fn flush_canvas<P: Panel>(
        &mut self,
        now_ms: u64,
        panel: &mut P,
        canvas: &mut Canvas,
    ) -> (Flush, Option<Rect>) {
        assert_eq!(
            canvas.grid(),
            self.grid,
            "the canvas's tiles are not the presenter's"
        );
        let mut tiles = core::mem::take(&mut self.damage);
        let stray = canvas.take_damage(&mut tiles);
        tiles.iter().for_each(|&i| self.mark(i));
        self.looked(tiles.len());
        self.damage = tiles;
        let stride = canvas.width();
        (
            self.flush(now_ms, panel, canvas.pixels_mut(), stride, |_, _, _, _| {}),
            stray,
        )
    }
}
