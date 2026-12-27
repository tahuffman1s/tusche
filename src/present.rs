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

use crate::canvas::Canvas;
use crate::pace::{Out, Pace, Sender};
use crate::panel::{Frame, Mode, Panel, Rect, Update};
use crate::tiles::{self, Cells, Grid, Join};

/// What a tile is drawn for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// To go out in a quick mode: black and white.
    Quick,
    /// The picture stands still and the tile goes out in the panel's greys: it may be
    /// drawn in real greys now, or left as it is.
    Clean,
}

/// Showing once more, in greys, what was shown quick, when the picture stands still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rest {
    /// How long no tile must have changed (ms).
    pub still_ms: u64,
    /// Quick updates of a tile after which its clean-up is a flash ([`Mode::Flash`]),
    /// which takes away the shadows the grey mode leaves. 0: never.
    pub flash_wear: u16,
    /// How long the panel is busy with a grey update (ms).
    pub grey_ms: u64,
    /// The most rectangles a clean-up is sent as.
    pub max_rects: usize,
    /// Each tile rests by itself: one that has stood for `still_ms` is cleaned while the
    /// rest of the picture goes on moving (a score that stands above a game). Without
    /// it nothing is cleaned until the whole picture stands.
    pub each_tile: bool,
    /// Clean by what is foreseen ([`crate::ghost`]) and not by count: a tile is cleaned
    /// only when a shadow would be seen on it, and flashed only when it is a strong one.
    pub foresee: Option<Foresee>,
}

/// Cleaning by the shadows foreseen. The two bounds are what the dots of a tile are off
/// on average, in hundredths of a 255th of the way from black to white, a dot on a flat
/// part of the picture counted twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Foresee {
    pub weights: crate::ghost::Weights,
    /// From here a tile is cleaned when it rests.
    pub clean: u32,
    /// From here its clean-up is a flash. 0: never.
    pub flash: u32,
    /// How long a dot takes to turn in the quick mode (ms; half as long is taken while
    /// the picture goes direct): a tile sent again sooner has turned dots on their way.
    pub turn_ms: u64,
}

impl Default for Foresee {
    fn default() -> Foresee {
        Foresee {
            weights: crate::ghost::Weights::default(),
            clean: 100,
            flash: 6000,
            turn_ms: 120,
        }
    }
}

impl Default for Rest {
    fn default() -> Rest {
        Rest {
            still_ms: 1000,
            flash_wear: 0,
            grey_ms: 900,
            max_rects: 4,
            each_tile: false,
            foresee: None,
        }
    }
}

/// Driving a little further what the quick modes left short, while the picture moves
/// ([`Mode::TopUp`], on a panel that has it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TopUp {
    /// What the panel is taken to leave, and to take away by a top-up. With
    /// [`Rest::foresee`] the weights given there are used, and its `turn_ms`.
    pub weights: crate::ghost::Weights,
    /// From here a tile is topped up: what its dots are off on average, as
    /// [`Foresee::clean`].
    pub from: u32,
    /// How long a dot takes to turn in the quick mode (ms; half as long is taken while
    /// the picture goes direct). A tile is topped up when it has stood this long, so
    /// that its dots have arrived.
    pub turn_ms: u64,
    /// How long the panel is busy with a top-up (ms).
    pub takes_ms: u64,
    /// The most rectangles a top-up is sent as.
    pub max_rects: usize,
    /// Top up what goes on moving too: a tile is topped up every `turn_ms` while it
    /// keeps changing, for the dots of it that have arrived meanwhile (the panel leaves
    /// the others alone), and not only once it stands. Without it a tile is topped up
    /// when it has stood for `turn_ms`.
    pub moving: bool,
}

impl Default for TopUp {
    fn default() -> TopUp {
        TopUp {
            weights: crate::ghost::Weights::default(),
            from: 100,
            turn_ms: 120,
            takes_ms: 30,
            max_rects: 2,
            moving: false,
        }
    }
}

/// Pacing a tile by how fast its picture moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BySpeed {
    /// How long a dot takes to turn in the quick mode (ms).
    pub dot_ms: u64,
    /// A tile goes out at once when no more than this share (percent) of the dots it
    /// would turn are still on their way from an earlier picture; otherwise it is held
    /// until they have arrived.
    pub turn_percent: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// How changed tiles are gathered into rectangles.
    pub join: Join,
    /// A tile that is as the panel has it is not sent. Without it every tile that is due
    /// goes out, changed or not (the panel drives only the dots that changed).
    pub skip_unchanged: bool,
    /// After the panel was full, all that waited goes as one rectangle.
    pub whole_after_full: bool,
    pub rest: Option<Rest>,
    /// Pace every dot by itself: how long a dot takes to turn in the quick mode (ms).
    /// For a panel that cannot turn a dot round on its way; see the module text.
    pub per_dot: Option<u64>,
    /// Send a tile at once where what moves in it moves gently, and hold it where it
    /// moves fast. See the module text, "by its speed".
    pub by_speed: Option<BySpeed>,
    /// The mode for what moves: [`Mode::Quick`], or [`Mode::Quick4`] for a picture drawn
    /// in four greys.
    pub quick: Mode,
    /// Go direct where the panel can: on every flush the panel is asked whether it has
    /// [`Mode::Direct`] now ([`Panel::supports`]), and what would go in [`Mode::Quick`]
    /// goes direct while it does, and quick again when it does not (a panel may have the
    /// mode only when warm, or lose it to a setting). So does what leaves the greys, which
    /// goes in [`Mode::Mono`] otherwise. Nothing else changes with it but
    /// the time a dot is taken to need where dots are paced ([`Options::per_dot`],
    /// [`Options::by_speed`]): half. On by default; a panel says it has the mode only
    /// when it does, so this costs nothing elsewhere. Not with [`Mode::Quick4`].
    pub direct: bool,
    /// Top up what stands, where the panel can: the panel is asked at every flush
    /// whether it has [`Mode::TopUp`] now, and while it does, a tile that was sent quick,
    /// has stood for a dot's turn and has a shadow foreseen on it is driven a little
    /// further. Off unless set. For a picture in black and white.
    pub top_up: Option<TopUp>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            join: Join::Runs,
            skip_unchanged: true,
            whole_after_full: false,
            rest: None,
            per_dot: None,
            by_speed: None,
            quick: Mode::Quick,
            direct: true,
            top_up: None,
        }
    }
}

/// What a flush did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flush {
    /// Nothing was due.
    Idle,
    /// Tiles were due, and all were as the panel has them.
    Unchanged,
    /// These went to the panel in quick modes (the updates: with those of a top-up that
    /// went in the same call).
    Sent { tiles: usize, updates: usize },
    /// These went in the panel's greys: the picture is at rest.
    Rested {
        tiles: usize,
        updates: usize,
        flash: bool,
    },
    /// The panel took no more; what was due is owed.
    Full,
}

/// What has gone to the panel since the presenter was made (or the counts were taken).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Calls the panel took, and the rectangles in them.
    pub presents: u64,
    pub updates: u64,
    /// Tiles sent, and tiles that were due but as the panel had them.
    pub tiles: u64,
    pub skipped: u64,
    /// Dots that were sent other than the panel had them: what the panel had to turn.
    pub dots: u64,
    /// Calls the panel refused.
    pub refused: u64,
    /// Clean-ups at rest.
    pub rests: u64,
    /// Tiles at rest that were not cleaned: no shadow was foreseen on them, or the
    /// panel's grey mode would have driven none of their dots
    /// ([`Panel::cleans_unchanged`]).
    pub spared: u64,
    /// Tiles topped up ([`Options::top_up`]).
    pub topped: u64,
}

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
        let turn_ms = if self.direct { turn_ms / 2 } else { turn_ms };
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

    /// Tile `i` as the panel can take it now, into `out`, and how many dots go and how
    /// many must wait. Dot by dot (`whole` none): the dots that are free and should be
    /// other than they are go, the rest stay as the panel has them. By its speed
    /// (`whole` a percentage): every dot that should change goes, on its way or not,
    /// unless more than that share of them are on their way: then none goes.
    fn stage(
        &mut self,
        i: usize,
        pixels: &[u8],
        stride: usize,
        now_ms: u64,
        whole: Option<u8>,
    ) -> (usize, usize) {
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        let (mut free, mut busy) = (0, 0);
        // A tile past its last dot has none on its way; otherwise each dot says.
        let (idle, now16, span) = (self.tile_busy[i] <= now_ms, now_ms as u16, self.span);
        for row in y..y + t {
            let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
            let at = row * w + x;
            if pixels[o..o + t] == self.shown[at..at + t] {
                continue;
            }
            for k in 0..t {
                if pixels[o + k] != self.shown[at + k] {
                    if idle || self.busy[at + k].wrapping_sub(now16).wrapping_sub(1) >= span {
                        self.out[o + k] = pixels[o + k];
                        free += 1;
                    } else {
                        busy += 1;
                    }
                }
            }
        }
        let Some(percent) = whole else {
            return (free, busy);
        };
        if busy * 100 > (free + busy) * percent as usize {
            // Too much of it is on its way: nothing of it goes.
            self.land(i, stride, false);
            return (0, free + busy);
        }
        if busy > 0 {
            for row in y..y + t {
                let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
                self.out[o..o + t].copy_from_slice(&pixels[o..o + t]);
            }
        }
        (free + busy, 0)
    }

    /// Dot by dot: tile `i` is about to have dots on their way for `ms` from `now_ms`.
    /// If it had none, what its dots say is old and is forgotten first.
    fn engage(&mut self, i: usize, now_ms: u64, ms: u64) {
        let ms = ms.min(60_000);
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        if self.tile_busy[i] <= now_ms {
            for row in y..y + t {
                self.busy[row * w + x..row * w + x + t].fill(now_ms as u16);
            }
        }
        self.tile_busy[i] = self.tile_busy[i].max(now_ms + ms);
        self.span = self.span.max(ms as u16);
    }

    /// Dot by dot: tile `i` goes to the panel as `out` has it: the dots that change are
    /// on their way for `ms` from `now_ms`, and one that was topped up for as much
    /// longer as that took (its turn pays the top-up back). Before the ghost counts the
    /// tile and before it is kept.
    fn stamp(&mut self, i: usize, stride: usize, now_ms: u64, ms: u64) {
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        let pays = match (&self.ghost, self.opts.top_up) {
            (Some(_), Some(top)) => top.takes_ms.min(1000),
            _ => 0,
        };
        self.engage(i, now_ms, ms + pays);
        for row in y..y + t {
            let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
            let at = row * w + x;
            if self.out[o..o + t] == self.shown[at..at + t] {
                continue;
            }
            for k in 0..t {
                if self.out[o + k] != self.shown[at + k] {
                    let topped =
                        pays > 0 && self.ghost.as_ref().is_some_and(|g| g.is_topped(at + k));
                    self.busy[at + k] = (now_ms + ms + if topped { pays } else { 0 }) as u16;
                }
            }
        }
    }

    /// Dot by dot: the panel took tile `i` as `out` has it, or did not (`out` is put
    /// back).
    fn land(&mut self, i: usize, stride: usize, took: bool) {
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        for row in y..y + t {
            let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
            let at = row * w + x;
            if self.out[o..o + t] == self.shown[at..at + t] {
                continue;
            }
            if took {
                self.shown[at..at + t].copy_from_slice(&self.out[o..o + t]);
            } else {
                self.out[o..o + t].copy_from_slice(&self.shown[at..at + t]);
            }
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
        if !matches!(flush, Flush::Full | Flush::Sent { .. }) {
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
                if panel.present(&frame, &b.top_updates).is_ok() {
                    self.top_done(now_ms, pixels, stride, &mut b);
                    self.stats.presents += 1;
                    self.stats.updates += b.top_updates.len() as u64;
                } else {
                    self.stats.refused += 1;
                    self.top_back(now_ms, &mut b);
                }
            }
        }
        self.bufs = b;
        flush
    }

    /// How long a dot takes to turn, for a top-up: one that was turned sooner is on its
    /// way and is left alone.
    fn top_turn(&self, top: &TopUp) -> u64 {
        if self.direct {
            top.turn_ms / 2
        } else {
            top.turn_ms
        }
    }

    /// Which tiles are topped up now, where the panel can: into `b.tops`, and as updates
    /// into `b.top_updates` (both empty when none is). `b.sent` are the tiles that go
    /// out in a quick mode in the same call, as `used` updates.
    fn top_plan<P: Panel>(
        &mut self,
        now_ms: u64,
        panel: &P,
        pixels: &[u8],
        stride: usize,
        used: usize,
        b: &mut Bufs,
    ) {
        b.tops.clear();
        b.top_updates.clear();
        let Some(top) = self.opts.top_up else { return };
        if now_ms < self.top_after
            || !self.short.contains(&true)
            || !panel.supports(Mode::TopUp)
            || self.sender.room(now_ms) < used + top.max_rects.max(1)
        {
            return;
        }
        let turn = self.top_turn(&top);
        // Dot by dot the panel is given the picture as it has it; otherwise the screen,
        // of which a tile that waits to go is not as the panel has it.
        let paced = self.out.len() == pixels.len();
        b.going.clear();
        b.going.resize(self.grid.len(), false);
        b.sent.iter().for_each(|&i| b.going[i] = true);
        for i in 0..self.grid.len() {
            if !self.short[i] {
                continue;
            }
            let stood = !b.going[i] && now_ms.saturating_sub(self.sent_ms[i]) >= turn;
            if top.moving {
                // Every dot's turn while it moves; once more when it stands.
                if !stood && now_ms.saturating_sub(self.looked_ms[i]) < turn {
                    continue;
                }
                self.looked_ms[i] = now_ms;
            } else if !stood
                || self.sender.marked(i)
                || (!paced && self.differs(i, pixels, stride) != 0)
            {
                continue;
            }
            // When it stands it is looked at for the last time: what is foreseen on it
            // changes only when it is sent again.
            self.short[i] = !stood;
            if self.ripe(i, now_ms, turn) >= top.from {
                b.tops.push(i);
            }
        }
        if b.tops.is_empty() {
            return;
        }
        tiles::rects_into(
            &b.tops,
            self.grid,
            top.max_rects.max(1),
            Join::Runs,
            &mut b.scratch,
            &mut b.top_cells,
        );
        b.top_updates.extend(b.top_cells.iter().map(|c| Update {
            rect: self.clipped(self.cells_rect(c)),
            mode: Mode::TopUp,
        }));
    }

    /// The panel took the top-up planned: the ghost counts it, and dot by dot the dots
    /// it drives are on their way meanwhile.
    fn top_done(&mut self, now_ms: u64, pixels: &[u8], stride: usize, b: &mut Bufs) {
        let Some(top) = self.opts.top_up else { return };
        if b.top_updates.is_empty() {
            return;
        }
        self.sender
            .flying_for(b.top_updates.len(), now_ms, top.takes_ms);
        let turn = self.top_turn(&top);
        let paced = self.out.len() == pixels.len();
        // The rectangles may take in tiles between those foreseen: what is as the panel
        // has it there, has arrived and is short is topped up too.
        for c in b.top_cells.iter() {
            for row in c.row..c.row + c.rows {
                for col in c.col..c.col + c.cols {
                    let i = row * self.grid.cols + col;
                    if paced {
                        self.hold(i, now_ms, top.takes_ms, turn);
                        self.count(i, Given::Same, stride, Mode::TopUp, now_ms);
                    } else {
                        self.count(i, Given::Screen(pixels), stride, Mode::TopUp, now_ms);
                    }
                }
            }
        }
        self.stats.topped += b.tops.len() as u64;
    }

    /// The panel refused the top-up planned: later.
    fn top_back(&mut self, now_ms: u64, b: &mut Bufs) {
        if b.tops.is_empty() {
            return;
        }
        self.top_after = now_ms + self.sender.pace().backoff_ms;
        b.tops.iter().for_each(|&i| self.short[i] = true);
        b.tops.clear();
        b.top_updates.clear();
    }

    /// Dot by dot: the dots of tile `i` that a top-up drives now are on their way for
    /// `takes` ms: none is asked to turn meanwhile.
    fn hold(&mut self, i: usize, now_ms: u64, takes: u64, turn_ms: u64) {
        let Some(ghost) = &self.ghost else { return };
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        if !(y..y + t).any(|row| ghost.any_off(x, row, t)) {
            return;
        }
        self.engage(i, now_ms, takes);
        let Some(ghost) = &self.ghost else { return };
        let (now16, span, takes) = (now_ms as u16, self.span, takes.min(60_000) as u16);
        for row in y..y + t {
            for k in row * w + x..row * w + x + t {
                let left = self.busy[k].wrapping_sub(now16);
                if (left.wrapping_sub(1) >= span || left < takes)
                    && ghost.is_ripe(k, now_ms, turn_ms)
                {
                    self.busy[k] = now16.wrapping_add(takes);
                }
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
            .map(|ms| (if direct { ms / 2 } else { ms }).min(60_000));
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
        if given.is_err() {
            self.stats.refused += 1;
            if dot_ms.is_some() {
                b.sent.iter().for_each(|&i| self.land(i, stride, false));
            }
            self.sender.not_sent(&b.sent, now_ms);
            self.top_back(now_ms, b);
            return Flush::Full;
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

    /// The picture stands still: what was shown quick, once more in greys.
    fn rest<P: Panel>(
        &mut self,
        now_ms: u64,
        panel: &mut P,
        pixels: &mut [u8],
        stride: usize,
        mut draw: impl FnMut(usize, Rect, Pass, &mut [u8]),
        b: &mut Bufs,
    ) -> Flush {
        let Some(rest) = self.opts.rest else {
            return Flush::Idle;
        };
        let still = if rest.each_tile {
            now_ms >= self.rest_after
        } else {
            self.sender.at_rest()
                && now_ms.saturating_sub(self.changed_ms) >= rest.still_ms
                && now_ms >= self.rest_after
        };
        if !still || !self.rough.contains(&true) || self.sender.room(now_ms) < rest.max_rects.max(1)
        {
            return Flush::Idle;
        }
        let Bufs {
            tiles,
            seen,
            cells,
            updates,
            scratch,
            ..
        } = b;
        tiles.clear();
        tiles.extend((0..self.grid.len()).filter(|&i| {
            self.rough[i]
                && (!rest.each_tile
                    || (!self.sender.marked(i)
                        && now_ms.saturating_sub(self.sent_ms[i]) >= rest.still_ms))
        }));
        let mut flash =
            rest.flash_wear > 0 && tiles.iter().any(|&i| self.wear[i] >= rest.flash_wear);
        if let Some(f) = rest.foresee {
            // Only where a shadow would be seen; the rest is as good as clean.
            seen.clear();
            seen.extend(tiles.iter().map(|&i| self.foreseen(i)));
            for (&i, &s) in tiles.iter().zip(seen.iter()) {
                if s < f.clean {
                    self.rough[i] = false;
                    self.stats.spared += 1;
                }
            }
            flash = f.flash > 0 && seen.iter().any(|&s| s >= f.flash);
            let mut k = 0;
            tiles.retain(|_| {
                k += 1;
                seen[k - 1] >= f.clean
            });
        }
        if tiles.is_empty() {
            return Flush::Idle;
        }
        for &i in tiles.iter() {
            draw(i, self.tile_rect(i), Pass::Clean, pixels);
        }
        // A grey update that drives only what changes does nothing for a tile that is
        // as the panel has it: such a tile is not sent (a flash drives every dot).
        let lazy = !panel.cleans_unchanged();
        self.lazy_grey = lazy;
        if lazy && !flash {
            tiles.retain(|&i| {
                let changed = self.differs(i, pixels, stride) != 0;
                if !changed {
                    self.rough[i] = false;
                    self.stats.spared += 1;
                }
                changed
            });
            if tiles.is_empty() {
                return Flush::Idle;
            }
        }
        // Nothing moves: the rectangles may take in tiles that are clean already.
        tiles::rects_into(tiles, self.grid, rest.max_rects, Join::Runs, scratch, cells);
        let mode = if flash { Mode::Flash } else { Mode::Grey };
        updates.clear();
        updates.extend(cells.iter().map(|c| Update {
            rect: self.cells_rect(c),
            mode,
        }));
        let height = pixels.len() / stride.max(1);
        if panel
            .present(
                &Frame {
                    pixels,
                    width: stride,
                    height,
                },
                updates,
            )
            .is_err()
        {
            // Later: the picture stays as it is meanwhile.
            self.stats.refused += 1;
            self.rest_after = now_ms + self.sender.pace().backoff_most_ms;
            return Flush::Full;
        }
        self.sender.flying_for(updates.len(), now_ms, rest.grey_ms);
        self.sender.freshen(tiles);
        for &i in tiles.iter() {
            self.count(i, Given::Screen(pixels), stride, mode, now_ms);
            self.keep(i, pixels, stride);
            self.rough[i] = false;
            if flash {
                self.wear[i] = 0;
            }
        }
        self.stats.presents += 1;
        self.stats.updates += updates.len() as u64;
        self.stats.rests += 1;
        Flush::Rested {
            tiles: tiles.len(),
            updates: updates.len(),
            flash,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pace::Leave;
    use crate::panel::Recorder;
    use crate::Ink;

    const AREA: Rect = Rect::new(20, 10, 160, 100);

    fn pace() -> Pace {
        Pace {
            gap_ms: 120,
            max_in_flight: 32,
            flight_ms: 300,
            leave: Leave::Together,
            ..Pace::default()
        }
    }

    /// A white canvas the panel has, in black and white, and its presenter.
    fn shown(opts: Options) -> (Canvas, Presenter, Recorder) {
        let mut c = Canvas::new(200, 120);
        c.set_tiles(AREA, 20);
        c.fill(Ink::White);
        c.take_damage(&mut Vec::new());
        let mut p = Presenter::new(AREA, 20, pace(), opts);
        p.redrawn_quick(&c.frame());
        (c, p, Recorder::default())
    }

    #[test]
    fn a_picture_drawn_again_at_every_look_comes_to_rest_when_nothing_in_it_changes() {
        let (mut c, mut p, mut panel) = shown(Options {
            rest: Some(Rest::default()),
            ..Options::default()
        });
        let mut rested = None;
        for look in 0..200u64 {
            // Cleared and drawn again every time: every tile is drawn in, none changes
            // once the box stands.
            let x = 40 + 3 * look.min(20) as i32;
            c.fill(Ink::White);
            c.rect(Rect::new(x, 35, 30, 30), Ink::Black);
            let (flush, _) = p.flush_canvas(look * 16, &mut panel, &mut c);
            if matches!(flush, Flush::Rested { .. }) {
                rested.get_or_insert(look * 16);
            }
        }
        // The box stood from 320 ms on; its last tiles went out a little after.
        let at = rested.expect("it never came to rest");
        assert!((1320..1700).contains(&at), "{at}");
        assert_eq!(p.stats().rests, 1);
        assert!(panel.updates().any(|u| u.mode == Mode::Grey));
    }

    #[test]
    fn a_grey_mode_that_drives_only_what_changes_is_not_sent_what_has_not() {
        let rest = |flash_wear| Options {
            rest: Some(Rest {
                flash_wear,
                ..Rest::default()
            }),
            ..Options::default()
        };
        let greys = |panel: &Recorder| {
            (panel.updates())
                .filter(|u| matches!(u.mode, Mode::Grey | Mode::Flash))
                .map(|u| u.mode)
                .collect::<Vec<_>>()
        };
        // A panel whose grey mode drives every dot: shown once more in greys, as ever.
        let (mut c, mut p, mut panel) = shown(rest(0));
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        p.flush_canvas(2000, &mut panel, &mut c);
        assert_eq!(greys(&panel), [Mode::Grey]);
        // One that drives only what changes: nothing would turn, so nothing is sent,
        // and the tile is not looked at again.
        let (mut c, mut p, mut panel) = shown(rest(0));
        panel.lazy_grey = true;
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        assert_eq!(p.flush_canvas(2000, &mut panel, &mut c).0, Flush::Idle);
        assert_eq!(p.flush_canvas(4000, &mut panel, &mut c).0, Flush::Idle);
        assert_eq!((greys(&panel), p.stats().spared), (vec![], 1));
        // What the program draws again in real greys for the clean-up does change: sent.
        let (mut c, mut p, mut panel) = shown(rest(0));
        panel.lazy_grey = true;
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        let stride = c.width();
        let flush = p.flush(
            2000,
            &mut panel,
            c.pixels_mut(),
            stride,
            |_, r, pass, px| {
                if pass == Pass::Clean {
                    px[(r.y as usize + 5) * stride + r.x as usize + 5] = 0x80;
                }
            },
        );
        assert!(matches!(flush, Flush::Rested { flash: false, .. }));
        // A flash drives every dot whatever the grey mode does.
        let (mut c, mut p, mut panel) = shown(rest(1));
        panel.lazy_grey = true;
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        p.flush_canvas(2000, &mut panel, &mut c);
        assert_eq!(greys(&panel), [Mode::Flash]);
    }

    #[test]
    fn what_stands_is_topped_up_where_the_panel_can() {
        let opts = Options {
            top_up: Some(TopUp::default()),
            ..Options::default()
        };
        let tops = |panel: &Recorder| {
            (panel.updates())
                .filter(|u| u.mode == Mode::TopUp)
                .map(|u| u.rect)
                .collect::<Vec<_>>()
        };
        // A panel without the mode is not sent it.
        let (mut c, mut p, mut panel) = shown(opts);
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        p.flush_canvas(500, &mut panel, &mut c);
        assert!(tops(&panel).is_empty() && p.foreseen(9) > 0);
        // One that has it: not while the dots are on their way, then once.
        let (mut c, mut p, mut panel) = shown(opts);
        panel.top_up = true;
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(1000, &mut panel, &mut c);
        let before = p.foreseen(9);
        p.flush_canvas(1100, &mut panel, &mut c);
        assert!(tops(&panel).is_empty());
        p.flush_canvas(1120, &mut panel, &mut c);
        assert_eq!(tops(&panel), [Rect::new(40, 30, 20, 20)]);
        // Less than half of it is kept (the weights' share, dot by dot).
        assert!((1..before / 2).contains(&p.foreseen(9)));
        p.flush_canvas(1400, &mut panel, &mut c);
        assert_eq!((tops(&panel).len(), p.stats().topped), (1, 1));
        // A tile that goes on changing is left alone until it stands.
        for k in 0..10 {
            c.rect(Rect::new(45 + k, 30, 1, 5), Ink::Black);
            p.flush_canvas(2000 + k as u64 * 120, &mut panel, &mut c);
        }
        assert_eq!(tops(&panel).len(), 1);
        p.flush_canvas(3200, &mut panel, &mut c);
        assert_eq!(tops(&panel).len(), 2);
        // A shadow too faint to be seen is not worth an update.
        c.rect(Rect::new(100, 50, 1, 1), Ink::Black);
        p.flush_canvas(4000, &mut panel, &mut c);
        p.flush_canvas(4200, &mut panel, &mut c);
        assert_eq!(tops(&panel).len(), 2);
    }

    #[test]
    fn what_moves_goes_direct_while_the_panel_can_and_quick_when_it_cannot() {
        let mode = |panel: &Recorder| panel.calls.last().unwrap()[0].mode;
        let (mut c, mut p, mut panel) = shown(Options::default());
        // A panel without the mode: quick, as ever.
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        assert_eq!((mode(&panel), p.is_direct()), (Mode::Quick, false));
        // It has it now (it has warmed up): the next thing that moves goes direct...
        panel.direct = true;
        c.rect(Rect::new(45, 35, 10, 10), Ink::White);
        p.flush_canvas(1000, &mut panel, &mut c);
        assert_eq!((mode(&panel), p.is_direct()), (Mode::Direct, true));
        // ...and quick again when it is gone, with nothing done by the program.
        panel.direct = false;
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(2000, &mut panel, &mut c);
        assert_eq!((mode(&panel), p.is_direct()), (Mode::Quick, false));
        // Turned off, or with a picture of four greys, the panel is not taken up on it.
        panel.direct = true;
        for opts in [
            Options {
                direct: false,
                ..Options::default()
            },
            Options {
                quick: Mode::Quick4,
                ..Options::default()
            },
        ] {
            let (mut c, mut p, _) = shown(opts);
            c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
            p.flush_canvas(0, &mut panel, &mut c);
            assert_eq!((mode(&panel), p.is_direct()), (opts.quick, false));
        }
    }

    #[test]
    fn what_leaves_the_greys_goes_direct_where_the_panel_can() {
        let mut c = Canvas::new(200, 120);
        c.set_tiles(AREA, 20);
        c.fill(Ink::White);
        c.take_damage(&mut Vec::new());
        let mut p = Presenter::new(AREA, 20, pace(), Options::default());
        p.redrawn(&c.frame());
        let mut panel = Recorder {
            direct: true,
            ..Recorder::default()
        };
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        // One tile that leaves them and, beside it, one that has: one picture, one update.
        c.rect(Rect::new(45, 35, 30, 10), Ink::White);
        c.rect(Rect::new(47, 37, 20, 2), Ink::Black);
        p.flush_canvas(1000, &mut panel, &mut c);
        let direct = |x, w| {
            vec![Update {
                rect: Rect::new(x, 30, w, 20),
                mode: Mode::Direct,
            }]
        };
        assert_eq!(panel.calls, vec![direct(40, 20), direct(40, 40)]);
        // The panel has lost the mode: what leaves the greys does so in the mode for it.
        p.redrawn(&c.frame());
        panel.direct = false;
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(2000, &mut panel, &mut c);
        assert_eq!(panel.calls[2][0].mode, Mode::Mono);
        // Nor does it go direct with a picture of four greys, or when that is turned off.
        panel.direct = true;
        for (opts, mode) in [
            (
                Options {
                    direct: false,
                    ..Options::default()
                },
                Mode::Mono,
            ),
            (
                Options {
                    quick: Mode::Quick4,
                    ..Options::default()
                },
                Mode::Quick4,
            ),
        ] {
            let (mut c, mut p, _) = shown(opts);
            p.redrawn(&c.frame());
            c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
            p.flush_canvas(0, &mut panel, &mut c);
            assert_eq!(panel.calls.last().unwrap()[0].mode, mode);
        }
    }

    /// On the simulated panel: a page at rest in real greys is turned, and is there in the
    /// direct mode's time, no dot of it left behind.
    #[test]
    fn a_page_in_greys_turns_in_the_direct_modes_time() {
        use crate::panel::Profile;
        let there_ms = |direct: bool| {
            let mut c = Canvas::new(200, 120);
            c.set_tiles(AREA, 20);
            c.fill(Ink::Grey(0x88));
            c.take_damage(&mut Vec::new());
            let mut panel = crate::sim::SimPanel::new(200, 120, Profile::default());
            panel.set_direct(direct);
            let all = Update {
                rect: Rect::new(0, 0, 200, 120),
                mode: Mode::Grey,
            };
            panel.at(0).present(&c.frame(), &[all]).unwrap();
            let mut p = Presenter::new(AREA, 20, pace(), Options::default());
            p.redrawn(&c.frame());
            c.rect(AREA, Ink::Black);
            let done = p.flush_canvas(1000, panel.at(1000), &mut c).0;
            assert!(matches!(done, Flush::Sent { tiles: 40, .. }));
            assert_eq!(panel.wear().blind, 0);
            let at = AREA.y as usize * 200 + AREA.x as usize;
            assert!(panel.view(3000)[at] < 40);
            (0..).find(|t| !panel.busy(1000 + t)).unwrap()
        };
        assert_eq!((there_ms(true), there_ms(false)), (60, 180));
    }

    #[test]
    fn what_was_drawn_goes_out_once_in_rectangles_of_whole_tiles() {
        let (mut c, mut p, mut panel) = shown(Options::default());
        assert_eq!(
            (p.grid(), p.area(), p.tile_rect(9)),
            (Grid::new(8, 5), AREA, Rect::new(40, 30, 20, 20))
        );
        c.rect(Rect::new(45, 35, 30, 10), Ink::Black);
        assert_eq!(
            p.flush_canvas(0, &mut panel, &mut c).0,
            Flush::Sent {
                tiles: 2,
                updates: 1
            }
        );
        assert_eq!(
            panel.calls,
            vec![vec![Update {
                rect: Rect::new(40, 30, 40, 20),
                mode: Mode::Quick
            }]]
        );
        assert_eq!(panel.screen, c.pixels());
        assert_eq!(p.flush_canvas(40, &mut panel, &mut c).0, Flush::Idle);
        let s = p.stats();
        assert_eq!(
            (s.presents, s.updates, s.tiles, s.dots, s.skipped),
            (1, 1, 2, 300, 0)
        );
    }

    #[test]
    fn a_tile_that_is_as_the_panel_has_it_is_not_sent() {
        let (mut c, mut p, mut panel) = shown(Options::default());
        // Drawn and wiped again before it was sent: the tiles were damaged, nothing turned.
        c.rect(Rect::new(45, 35, 30, 10), Ink::Black);
        c.rect(Rect::new(45, 35, 30, 10), Ink::White);
        assert_eq!(p.flush_canvas(0, &mut panel, &mut c).0, Flush::Unchanged);
        assert!(panel.calls.is_empty());
        assert_eq!(p.stats().skipped, 2);
        // Asked to send whatever is due: they go.
        let (mut c, mut p, mut panel) = shown(Options {
            skip_unchanged: false,
            ..Options::default()
        });
        c.rect(Rect::new(45, 35, 30, 10), Ink::Black);
        c.rect(Rect::new(45, 35, 30, 10), Ink::White);
        assert_eq!(
            p.flush_canvas(0, &mut panel, &mut c).0,
            Flush::Sent {
                tiles: 2,
                updates: 1
            }
        );
    }

    #[test]
    fn what_the_panel_refuses_is_sent_again_after_a_pause() {
        let (mut c, mut p, mut panel) = shown(Options {
            whole_after_full: true,
            ..Options::default()
        });
        c.rect(Rect::new(25, 15, 5, 5), Ink::Black);
        c.rect(Rect::new(165, 95, 5, 5), Ink::Black);
        panel.full = true;
        assert_eq!(p.flush_canvas(0, &mut panel, &mut c).0, Flush::Full);
        assert_eq!(
            p.flush_canvas(40, &mut panel, &mut c).0,
            Flush::Idle,
            "a pause first"
        );
        assert_eq!((panel.refused, p.stats().refused), (1, 1));
        panel.full = false;
        // All that waited as one rectangle, though the two tiles are far apart.
        assert_eq!(
            p.flush_canvas(120, &mut panel, &mut c).0,
            Flush::Sent {
                tiles: 2,
                updates: 1
            }
        );
        assert_eq!(panel.calls[0][0].rect, AREA);
        assert_eq!(panel.screen, c.pixels());
    }

    #[test]
    fn tiles_shown_in_greys_leave_them_in_the_mode_that_drives_from_greys() {
        let (mut c, mut p, mut panel) = shown(Options::default());
        p.redrawn(&c.frame());
        c.dot(25, 15, Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        c.dot(26, 15, Ink::Black);
        c.dot(165, 95, Ink::Black);
        p.flush_canvas(200, &mut panel, &mut c);
        let modes: Vec<Vec<Mode>> = panel
            .calls
            .iter()
            .map(|c| c.iter().map(|u| u.mode).collect())
            .collect();
        assert_eq!(modes, vec![vec![Mode::Mono], vec![Mode::Mono, Mode::Quick]]);
        assert_eq!(
            panel.calls[1][0].rect,
            Rect::new(160, 90, 20, 20),
            "the one that leaves the greys first"
        );
    }

    #[test]
    fn the_picture_at_rest_is_shown_once_more_in_greys() {
        let rest = Rest {
            still_ms: 500,
            flash_wear: 3,
            ..Rest::default()
        };
        let (mut c, mut p, mut panel) = shown(Options {
            rest: Some(rest),
            ..Options::default()
        });
        c.dot(25, 15, Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        assert_eq!(
            p.flush_canvas(400, &mut panel, &mut c).0,
            Flush::Idle,
            "not still long enough"
        );
        // The program may draw the tile in real greys for it.
        let stride = c.width();
        let mut asked = Vec::new();
        let done = p.flush(500, &mut panel, c.pixels_mut(), stride, |i, r, pass, px| {
            asked.push((i, r, pass));
            px[15 * stride + 27] = 0x88;
        });
        assert_eq!(
            done,
            Flush::Rested {
                tiles: 1,
                updates: 1,
                flash: false
            }
        );
        assert_eq!(asked, vec![(0, Rect::new(20, 10, 20, 20), Pass::Clean)]);
        assert_eq!(
            panel.calls[1],
            vec![Update {
                rect: Rect::new(20, 10, 20, 20),
                mode: Mode::Grey
            }]
        );
        assert_eq!(panel.screen[15 * 200 + 27], 0x88);
        assert_eq!(
            p.flush_canvas(2000, &mut panel, &mut c).0,
            Flush::Idle,
            "once"
        );
        // It is in greys now: its next change leaves them. Worn by three quick updates,
        // its clean-up is a flash.
        for k in 0..3 {
            c.dot(30 + k, 15, Ink::Black);
            p.flush_canvas(3000 + k as u64 * 200, &mut panel, &mut c);
        }
        assert_eq!(panel.calls[2][0].mode, Mode::Mono);
        assert_eq!(panel.calls[3][0].mode, Mode::Quick);
        assert_eq!(
            p.flush_canvas(5000, &mut panel, &mut c).0,
            Flush::Rested {
                tiles: 1,
                updates: 1,
                flash: true
            }
        );
        assert_eq!(panel.calls.last().unwrap()[0].mode, Mode::Flash);
        // A panel that is full then: again later, and nothing is lost.
        c.dot(40, 15, Ink::Black);
        p.flush_canvas(6000, &mut panel, &mut c);
        panel.full = true;
        assert_eq!(p.flush_canvas(7000, &mut panel, &mut c).0, Flush::Full);
        panel.full = false;
        assert_eq!(p.flush_canvas(7100, &mut panel, &mut c).0, Flush::Idle);
        assert!(matches!(
            p.flush_canvas(8000, &mut panel, &mut c).0,
            Flush::Rested { .. }
        ));
    }

    #[test]
    fn dot_by_dot_no_dot_is_asked_to_turn_on_its_way() {
        use crate::{Profile, SimPanel};
        // A bar that slides a dot at every look, sixty looks a second, for a second.
        let run = |per_dot: Option<u64>| {
            let profile = Profile::default();
            let mut c = Canvas::new(200, 120);
            c.set_tiles(AREA, 20);
            c.fill(Ink::White);
            c.take_damage(&mut Vec::new());
            let mut p = Presenter::new(
                AREA,
                20,
                Pace::looks(&profile, 60),
                Options {
                    per_dot,
                    ..Options::default()
                },
            );
            p.redrawn_quick(&c.frame());
            let mut panel = SimPanel::new(200, 120, profile);
            for look in 0..60u64 {
                let now = look * 1000 / 60;
                c.fill(Ink::White);
                c.rect(Rect::new(30 + look as i32, 30, 12, 60), Ink::Black);
                p.flush_canvas(now, panel.at(now), &mut c);
            }
            // It stops: what is owed still goes, and the panel ends as the picture is.
            for look in 60..90u64 {
                let now = look * 1000 / 60;
                p.flush_canvas(now, panel.at(now), &mut c);
            }
            assert!(p.at_rest(), "nothing is left waiting");
            let wrong = panel
                .view(3000)
                .iter()
                .zip(c.pixels())
                .filter(|(a, b)| a.abs_diff(**b) > 70)
                .count();
            assert_eq!(wrong, 0, "the picture has arrived");
            (panel.wear(), p.stats())
        };
        let (tiles, _) = run(None);
        let (dots, stats) = run(Some(120));
        assert!(
            tiles.turned_round > 200,
            "tile by tile, dots are turned round: {}",
            tiles.turned_round
        );
        assert_eq!(dots.turned_round, 0);
        assert_eq!((dots.refused, stats.refused), (0, 0));
        assert!(dots.quick_turns <= tiles.quick_turns);
    }

    #[test]
    fn a_rectangle_marks_the_tiles_it_touches() {
        let (mut c, mut p, mut panel) = shown(Options {
            skip_unchanged: false,
            ..Options::default()
        });
        p.mark_rect(Rect::new(0, 0, 45, 35));
        p.mark_rect(Rect::new(500, 500, 10, 10));
        let stride = c.width();
        let done = p.flush(0, &mut panel, c.pixels_mut(), stride, |_, _, _, _| {});
        assert_eq!(
            done,
            Flush::Sent {
                tiles: 4,
                updates: 1
            }
        );
        assert_eq!(panel.calls[0][0].rect, Rect::new(20, 10, 40, 40));
    }
}
