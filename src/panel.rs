//! What a panel is to Tusche.
//!
//! Tusche does not talk to a device. A program gives it a [`Panel`]: something that takes
//! a picture and a list of rectangles to show, each in a [`Mode`], and may say that it is
//! [`Full`]. A [`Profile`] describes the panel's limits; [`Pace`](crate::pace::Pace) can be
//! made from one.

#[allow(unused_imports)]
use crate::prelude::*;

/// A rectangle of the screen, in panel dots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> i32 {
        self.x + self.w as i32
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h as i32
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// What both hold.
    pub fn intersect(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = (self.right().min(o.right()), self.bottom().min(o.bottom()));
        Rect::new(x, y, (r - x).max(0) as u32, (b - y).max(0) as u32)
    }

    /// The least rectangle that holds both.
    pub fn union(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        let (r, b) = (self.right().max(o.right()), self.bottom().max(o.bottom()));
        Rect::new(x, y, (r - x) as u32, (b - y) as u32)
    }
}

/// How a rectangle is driven. Panels name their modes differently (A2, DU, GL16, GC16
/// and others); these are the kinds a moving picture needs. There may be more in time: a
/// `match` over them outside this crate needs an arm for the rest (show a mode a panel
/// does not know as [`Mode::Quick`], and say so in [`Panel::supports`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Mode {
    /// The quickest: black and white, and only a dot that is black or white now is driven.
    /// For what moves.
    Quick,
    /// Quicker still, on a panel that has it ([`Panel::supports`]): black and white, each
    /// dot driven straight to where it should be. A quick mode usually drives a dot the
    /// wrong way first, where nothing is seen, so that the turn evens itself out; this one
    /// leaves that half out, so a dot is seen to move at once and is there in about half
    /// the time. The driver keeps count of what each dot is owed and pays it when the dot
    /// turns back or is shown in greys again, so what was shown direct should be shown in
    /// [`Mode::Grey`] once it stands still ([`crate::present::Rest`] does). A dot is driven
    /// from a grey too. A panel without the mode shows it as [`Mode::Quick`].
    Direct,
    /// Quick, in four greys (black, two greys, white): smoother greys for what moves, on
    /// a panel that has such a mode. A dot is driven from any of the four.
    Quick4,
    /// Black and white, driving a dot from a grey too: for a dot's first change after it
    /// was shown in greys, where the panel has no [`Mode::Direct`].
    Mono,
    /// The panel's greys, changed dots only, without a flash: for what stands still.
    Grey,
    /// The panel's greys with a flash of every dot: takes shadows away.
    Flash,
    /// A little more of the same, on a panel that has it ([`Panel::supports`]): a dot
    /// that is black or white, at rest and as the picture has it is driven a few frames
    /// further towards what it is, which takes away most of what the quick modes left it
    /// short. No dot changes and none is turned, so it takes a fraction of a quick turn
    /// ([`Profile::top_up_ms`]) and goes on while the rest of the picture moves. A dot
    /// that is on its way, or other than the picture has it, is left alone, and so is
    /// one that was topped up already since it last turned. What a top-up drives is
    /// driven one way only: the panel must keep count of it as it does for
    /// [`Mode::Direct`], and pay it when the dot next turns or is shown in greys. A panel
    /// without the mode does nothing with it.
    TopUp,
}

/// One rectangle to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Update {
    pub rect: Rect,
    pub mode: Mode,
}

/// The whole screen as it should be: one byte a dot, 0 black to 255 white.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub pixels: &'a [u8],
    pub width: usize,
    pub height: usize,
}

/// The panel takes no more updates now: the same again a moment later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

pub trait Panel {
    /// Show `updates` of `frame`, all of them or none.
    fn present(&mut self, frame: &Frame, updates: &[Update]) -> Result<(), Full>;

    /// Whether the panel has this mode, now: it can change while a program runs (a
    /// panel may have its direct mode only when it is warm enough), so ask when it
    /// matters, as [`crate::Presenter`] does on every flush. Every panel has the modes
    /// but [`Mode::Direct`] and [`Mode::TopUp`], which it must say it has.
    fn supports(&self, mode: Mode) -> bool {
        !matches!(mode, Mode::Direct | Mode::TopUp)
    }

    /// Whether a grey update ([`Mode::Grey`]) also drives a dot that is as asked, where
    /// a quick mode left it short: that is what makes showing a picture once more in
    /// greys take its shadows away. Many drivers drive only the dots that are asked to
    /// change; one that says so here is not sent a grey update of what has not changed
    /// (it would turn nothing and take a place in the driver for nothing).
    fn cleans_unchanged(&self) -> bool {
        true
    }
}

/// A panel's limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    /// Updates the driver holds at once before it refuses more.
    pub max_updates: usize,
    /// How long the quick mode takes to turn a dot (ms).
    pub quick_ms: u64,
    /// How long the grey mode takes (ms).
    pub grey_ms: u64,
}

impl Profile {
    /// A profile from what a driver says of itself: how many frames a second the panel
    /// is driven at, how many frames its quick and its grey mode take now (they grow as
    /// the panel cools, so ask again when it matters), and how many updates it holds.
    /// (eros's driver gives these as `frame_rate` and `frames[8]`, `frames[3]` of
    /// `EROS_IOC_INFO`: at 25 degrees 85, 36 and 60, so 423 and 705 ms.)
    ///
    /// ```
    /// let p = tusche::Profile::of_frames(85, 36, 60, 64);
    /// assert_eq!((p.quick_ms, p.direct_ms(), p.grey_ms, p.max_updates), (423, 211, 705, 64));
    /// ```
    pub fn of_frames(frame_rate: u32, quick: u32, grey: u32, max_updates: usize) -> Profile {
        let ms = |frames: u32| frames as u64 * 1000 / frame_rate.max(1) as u64;
        Profile {
            max_updates,
            quick_ms: ms(quick),
            grey_ms: ms(grey),
        }
    }

    /// How long [`Mode::Direct`] takes to turn a dot (ms): half the quick mode's time.
    pub fn direct_ms(&self) -> u64 {
        self.quick_ms / 2
    }

    /// How long [`Mode::TopUp`] drives a dot (ms): a quarter of the quick mode's time.
    pub fn top_up_ms(&self) -> u64 {
        self.quick_ms / 4
    }
}

impl Default for Profile {
    /// A common electrophoretic panel behind a driver that queues 64 updates.
    fn default() -> Profile {
        Profile {
            max_updates: 64,
            quick_ms: 120,
            grey_ms: 450,
        }
    }
}

/// A panel that shows nothing and keeps what it was asked to show: for tests, and to see
/// what a program sends.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    /// Every call that was taken: its updates, in order.
    pub calls: Vec<Vec<Update>>,
    /// The screen as of the last call taken.
    pub screen: Vec<u8>,
    /// While set, the panel is full: calls are refused (and counted).
    pub full: bool,
    pub refused: usize,
    /// Whether it says it has [`Mode::Direct`].
    pub direct: bool,
    /// Whether it says it has [`Mode::TopUp`].
    pub top_up: bool,
    /// Whether it says its grey mode drives only the dots that change
    /// ([`Panel::cleans_unchanged`] is then false).
    pub lazy_grey: bool,
}

impl Recorder {
    /// Every update taken, call after call.
    pub fn updates(&self) -> impl Iterator<Item = &Update> {
        self.calls.iter().flatten()
    }
}

impl Panel for Recorder {
    fn present(&mut self, frame: &Frame, updates: &[Update]) -> Result<(), Full> {
        if self.full {
            self.refused += 1;
            return Err(Full);
        }
        self.calls.push(updates.to_vec());
        self.screen.clear();
        self.screen.extend_from_slice(frame.pixels);
        Ok(())
    }

    fn supports(&self, mode: Mode) -> bool {
        match mode {
            Mode::Direct => self.direct,
            Mode::TopUp => self.top_up,
            _ => true,
        }
    }

    fn cleans_unchanged(&self) -> bool {
        !self.lazy_grey
    }
}
