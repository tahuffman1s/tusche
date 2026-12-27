//! What a panel is to Tusche.
//!
//! Tusche does not talk to a device. A program gives it a [`Panel`]: something that takes
//! a picture and a list of rectangles to show, each in a [`Mode`], and may say that it
//! takes no more now, or that it failed ([`Refused`]). A [`Profile`] describes the panel's limits; [`Pace`](crate::pace::Pace) can be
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

/// Why a panel did not take a call.
///
/// The two are told apart because they ask for different things: a panel that is full
/// takes the same a moment later, and a [`Presenter`](crate::Presenter) sends it again by
/// itself; one that failed may never take it, and the program is told
/// ([`Flush::Failed`](crate::present::Flush::Failed)) so that it can stop asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Refused {
    /// The panel takes no more updates now: the same again a moment later.
    Full,
    /// The panel could not show it, and not for want of room: no power, too cold, a
    /// fault of the device. What it was is the panel's own to keep and to say.
    Failed,
}

impl core::fmt::Display for Refused {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Refused::Full => "the panel takes no more updates now",
            Refused::Failed => "the panel could not show the update",
        })
    }
}

impl core::error::Error for Refused {}

pub trait Panel {
    /// Show `updates` of `frame`, all of them or none.
    fn present(&mut self, frame: &Frame, updates: &[Update]) -> Result<(), Refused>;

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

/// A panel's limits: how much its driver holds, and how long each of its modes takes.
///
/// The times change with the panel's warmth (a cold panel is slower), so a program that
/// runs long asks its driver again now and then, makes a new profile and gives what is
/// made of it to its presenter ([`Presenter::set_pace`](crate::Presenter::set_pace),
/// [`Presenter::set_options`](crate::Presenter::set_options)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    /// Updates the driver holds at once before it refuses more.
    pub max_updates: usize,
    /// How long the quick mode takes to turn a dot (ms).
    pub quick_ms: u64,
    /// How long the grey mode takes (ms).
    pub grey_ms: u64,
    /// How long [`Mode::Direct`] takes to turn a dot (ms). Half the quick mode's time
    /// where the driver says nothing else ([`Profile::new`]).
    pub direct_ms: u64,
    /// How long [`Mode::TopUp`] drives a dot (ms). A quarter of the quick mode's time
    /// where the driver says nothing else ([`Profile::new`]).
    pub top_up_ms: u64,
}

impl Profile {
    /// A profile from the times of the quick and the grey mode (ms). The direct mode is
    /// taken to be half the quick one and a top-up a quarter, which is what they are on
    /// the simulated panel; a driver that knows better says so
    /// ([`with_direct_ms`](Profile::with_direct_ms),
    /// [`with_top_up_ms`](Profile::with_top_up_ms)).
    ///
    /// ```
    /// let p = tusche::Profile::new(64, 120, 450);
    /// assert_eq!((p.direct_ms, p.top_up_ms), (60, 30));
    /// ```
    pub const fn new(max_updates: usize, quick_ms: u64, grey_ms: u64) -> Profile {
        Profile {
            max_updates,
            quick_ms,
            grey_ms,
            direct_ms: quick_ms / 2,
            top_up_ms: quick_ms / 4,
        }
    }

    /// How long a number of the panel's frames takes (ms), at so many frames a second.
    pub const fn frames_ms(frame_rate: u32, frames: u32) -> u64 {
        let rate = if frame_rate == 0 { 1 } else { frame_rate };
        frames as u64 * 1000 / rate as u64
    }

    /// A profile from what a driver says of itself: how many frames a second the panel
    /// is driven at, how many frames its quick and its grey mode take now (they grow as
    /// the panel cools, so ask again when it matters), and how many updates it holds.
    /// (eros's driver gives these as `frame_rate` and `frames[8]`, `frames[3]` of
    /// `EROS_IOC_INFO`: at 25 degrees 85, 36 and 60, so 423 and 705 ms.) The direct mode
    /// and the top-up are taken as in [`Profile::new`]; where the driver gives their
    /// frames too, say them ([`with_direct_frames`](Profile::with_direct_frames),
    /// [`with_top_up_frames`](Profile::with_top_up_frames)).
    ///
    /// ```
    /// use tusche::Profile;
    /// let p = Profile::of_frames(85, 36, 60, 64);
    /// assert_eq!((p.quick_ms, p.direct_ms, p.grey_ms, p.max_updates), (423, 211, 705, 64));
    /// // eros's direct mode is 18 frames and its top-up would be 12: a third of the quick
    /// // mode, not the quarter that is guessed.
    /// let p = p.with_direct_frames(85, 18).with_top_up_frames(85, 12);
    /// assert_eq!((p.direct_ms, p.top_up_ms), (211, 141));
    /// ```
    pub const fn of_frames(frame_rate: u32, quick: u32, grey: u32, max_updates: usize) -> Profile {
        Profile::new(
            max_updates,
            Profile::frames_ms(frame_rate, quick),
            Profile::frames_ms(frame_rate, grey),
        )
    }

    /// The same with a direct mode that takes this long (ms).
    pub const fn with_direct_ms(mut self, ms: u64) -> Profile {
        self.direct_ms = ms;
        self
    }

    /// The same with a top-up that takes this long (ms).
    pub const fn with_top_up_ms(mut self, ms: u64) -> Profile {
        self.top_up_ms = ms;
        self
    }

    /// The same with a direct mode of so many frames, as the driver gives them.
    pub const fn with_direct_frames(self, frame_rate: u32, frames: u32) -> Profile {
        self.with_direct_ms(Profile::frames_ms(frame_rate, frames))
    }

    /// The same with a top-up of so many frames, as the driver gives them.
    pub const fn with_top_up_frames(self, frame_rate: u32, frames: u32) -> Profile {
        self.with_top_up_ms(Profile::frames_ms(frame_rate, frames))
    }
}

impl Default for Profile {
    /// A common electrophoretic panel behind a driver that queues 64 updates.
    fn default() -> Profile {
        Profile::new(64, 120, 450)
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
    /// While set, the panel fails: calls are refused with [`Refused::Failed`] (and
    /// counted).
    pub failing: bool,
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
    fn present(&mut self, frame: &Frame, updates: &[Update]) -> Result<(), Refused> {
        if self.full || self.failing {
            self.refused += 1;
            return Err(if self.failing {
                Refused::Failed
            } else {
                Refused::Full
            });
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
