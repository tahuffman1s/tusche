//! A panel made of numbers: what an e-ink screen would show, and when.
//!
//! [`SimPanel`] is a [`Panel`] that models the things that make e-ink hard, well enough
//! to see a program's choices and to measure them without a device:
//!
//! - **A dot takes time to turn.** An update starts its dots towards what they should
//!   be; each gets there after the mode's time ([`Profile::quick_ms`] or
//!   [`Profile::grey_ms`]), and is in between meanwhile. A dot that is asked to turn
//!   again on its way turns round from where it is.
//! - **The quick mode is black and white, and blind to greys.** It drives a dot only
//!   from black or white: a dot that was last shown as a grey stays as it is. That is
//!   why a tile leaves the greys in [`Mode::Mono`], or in [`Mode::Direct`] where there is one.
//! - **Quick turns leave shadows.** A dot turned quick does not come all the way: a
//!   little of what it was stays, more each time, until a grey update takes most of it
//!   away or a flash all of it.
//! - **A top-up, on a panel that has one** ([`SimPanel::with_top_up`]): [`Mode::TopUp`]
//!   drives a dot that is at rest and as asked a little further, in a quarter of the
//!   quick mode's time, and takes most of its shadow away ([`Ink::top_up_keeps`]). The
//!   dot's next turn pays that back: it takes as much longer, and ends where it would
//!   have without the top-up.
//! - **What a dot is owed.** Most modes drive a dot as much one way as the other. The
//!   direct mode and a top-up do not: what they drive one way only is owed
//!   ([`SimPanel::owed_most`]) until the dot turns back or is shown in greys. A dot is
//!   topped up once between two turns, so what it is owed is never more than one direct
//!   turn and one top-up.
//! - **Some drivers cannot turn a dot round.** With [`SimPanel::without_turning`] a dot
//!   asked to turn again on its way arrives first.
//! - **The driver holds only so many updates.** More than [`Profile::max_updates`] on
//!   their way, and the panel is full ([`Refused::Full`]).
//!
//! Time is passed in ([`SimPanel::at`]). [`SimPanel::view`] is what an eye would see at
//! a moment.

#[allow(unused_imports)]
use crate::prelude::*;

use alloc::collections::VecDeque;

use crate::panel::{Frame, Mode, Panel, Profile, Refused, Update};

/// How much of a quick turn is left undone, of 255, and the most that builds up.
const SHADOW: i16 = 10;
const SHADOW_MOST: i16 = 60;

/// How a panel's ink leaves shadows: the numbers a real panel hides, here to be set, so
/// that what is built on the simulated panel can be tried on panels unlike each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    /// What a quick turn leaves undone, of 255.
    pub shadow: i16,
    /// The most that builds up.
    pub most: i16,
    /// A turn started while the dot was still on its way leaves this much more.
    pub rushed: i16,
    /// What a grey update keeps of a shadow, in hundredths.
    pub grey_keeps: i16,
    /// A grey update drives a dot that is as asked too, where a quick mode left it
    /// short (a driver that keeps count of what its quick modes left does; many drive
    /// only the dots that are asked to change).
    pub grey_cleans: bool,
    /// What a top-up ([`Mode::TopUp`]) keeps of a shadow, in hundredths.
    pub top_up_keeps: i16,
}

impl Default for Ink {
    fn default() -> Ink {
        Ink {
            shadow: SHADOW,
            most: SHADOW_MOST,
            rushed: 0,
            grey_keeps: 25,
            grey_cleans: false,
            top_up_keeps: 30,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Dot {
    /// Where it was when it was last started, and where it is going (0 to 255).
    from: u8,
    to: u8,
    /// What it was last asked to be (its shadow apart).
    asked: u8,
    /// When it started (ms) and how long it takes.
    start: u64,
    takes: u16,
    /// A flash: it goes by way of the other end.
    flash: bool,
    /// What quick turns have left undone: it is this much from what it was asked to be,
    /// towards what it was before.
    shadow: i16,
    /// On a panel that cannot turn a dot round: what it was asked to be while on its
    /// way, to be started when it has arrived (what, in which mode, taking how long).
    then: Option<(u8, Mode, u16)>,
    /// It was topped up since it last turned, for so long (ms; 0: it was not): not again
    /// before it turns, and that turn pays it, taking as much longer.
    topped: u16,
    /// What it was driven one way only (ms; above 0 towards black), and since when.
    owed: i16,
    owed_since: u64,
}

impl Dot {
    /// Start towards `new` at `now`, in a mode that takes `takes`.
    fn drive(&mut self, new: u8, mode: Mode, takes: u16, now: u64, wear: &mut Wear, ink: &Ink) {
        if mode == Mode::TopUp {
            // Only a dot that is as asked, at rest and short of where it should be.
            if new != self.asked
                || self.shadow == 0
                || self.topped != 0
                || now < self.start + self.takes as u64
            {
                return;
            }
            if self.owed == 0 {
                self.owed_since = now;
            }
            let towards = if new < 128 { 1 } else { -1 };
            // It is driven nearer to where it should be; what it has been turned stays
            // as it is, for the turn that pays this back to go on from.
            let shown = self.shadow * ink.top_up_keeps / 100;
            *self = Dot {
                from: self.to,
                to: (new as i16 + shown).clamp(0, 255) as u8,
                start: now,
                takes,
                flash: false,
                then: None,
                topped: takes.max(1),
                owed: self.owed + towards * takes as i16,
                ..*self
            };
            wear.top_ups += 1;
            return;
        }
        if mode != Mode::Flash
            && new == self.asked
            && !(mode == Mode::Grey && ink.grey_cleans && self.shadow != 0)
        {
            return;
        }
        let blind = match mode {
            Mode::Quick => self.asked != 0 && self.asked != 255,
            Mode::Quick4 => self.asked % 85 != 0,
            _ => false,
        };
        if blind {
            // The quick modes do not drive a dot from a grey that is not theirs.
            wear.blind += 1;
            return;
        }
        let here = self.now_at(now);
        let rushed = now < self.start + self.takes as u64;
        if rushed {
            wear.turned_round += 1;
        }
        // A dot turned while it is topped up was at rest but for that: it loses no more
        // by it than a dot turned at rest.
        let left = ink.shadow
            + if rushed && self.topped == 0 {
                ink.rushed
            } else {
                0
            };
        // A quick turn leaves a little of what the dot was; a grey update takes most
        // of the shadows away, a flash all of them.
        let shadow = match mode {
            Mode::Quick | Mode::Direct | Mode::Quick4 | Mode::Mono => (self.shadow
                + if new > self.asked { -left } else { left })
            .clamp(-ink.most, ink.most),
            Mode::Grey => self.short(ink) * ink.grey_keeps / 100,
            Mode::Flash | Mode::TopUp => 0,
        };
        // The direct mode drives one way only: that is owed, unless the dot was owed
        // the other way, which this turn pays. Every other mode pays what was owed.
        let towards = if new < self.asked { 1 } else { -1 };
        let owed = match mode {
            Mode::Direct if self.owed * towards >= 0 => towards * takes as i16,
            _ => 0,
        };
        *self = Dot {
            from: here,
            to: (new as i16 + shadow).clamp(0, 255) as u8,
            asked: new,
            start: now,
            // A dot that was topped up is driven that much longer: the top-up is paid.
            takes: takes + self.topped,
            flash: mode == Mode::Flash,
            shadow,
            then: None,
            topped: 0,
            owed,
            owed_since: if self.owed == 0 { now } else { self.owed_since },
        };
        match mode {
            Mode::Direct => {
                wear.quick_turns += 1;
                wear.direct_turns += 1;
            }
            Mode::Quick | Mode::Quick4 | Mode::Mono => wear.quick_turns += 1,
            Mode::Grey | Mode::Flash => wear.grey_turns += 1,
            Mode::TopUp => {}
        }
    }

    /// How far it is from what it was asked to be, once it has come to rest: what the
    /// quick turns left, less what a top-up took away.
    fn short(&self, ink: &Ink) -> i16 {
        if self.topped != 0 {
            self.shadow * ink.top_up_keeps / 100
        } else {
            self.shadow
        }
    }

    /// What waited for it to arrive is started, if it has arrived by `now`.
    fn arrive(&mut self, now: u64, wear: &mut Wear, ink: &Ink) {
        let end = self.start + self.takes as u64;
        if let (Some((new, mode, takes)), true) = (self.then, now >= end) {
            self.then = None;
            self.drive(new, mode, takes, end, wear, ink);
        }
    }

    /// Where it is at `now`, what waits for it to arrive taken into account.
    fn at(&self, now: u64, ink: &Ink) -> u8 {
        let mut d = *self;
        d.arrive(now, &mut Wear::default(), ink);
        d.now_at(now)
    }

    fn now_at(&self, now: u64) -> u8 {
        let t = now.saturating_sub(self.start);
        if self.takes == 0 || t >= self.takes as u64 {
            return self.to;
        }
        let (from, to, k) = (self.from as i64, self.to as i64, t as i64);
        let n = self.takes as i64;
        if self.flash {
            // To the far end first, then back to where it should be.
            let far = if self.to < 128 { 255 } else { 0 };
            return if 2 * k < n {
                (from + (far - from) * 2 * k / n) as u8
            } else {
                (far + (to - far) * (2 * k - n) / n) as u8
            };
        }
        (from + (to - from) * k / n) as u8
    }
}

/// What the panel did since it was made (or the counts were taken).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wear {
    /// Calls taken and refused, and the rectangles in the calls taken.
    pub calls: u64,
    pub refused: u64,
    pub updates: u64,
    /// Dots started on a turn, by kind of mode.
    pub quick_turns: u64,
    pub grey_turns: u64,
    /// Those of the quick turns that went in the direct mode.
    pub direct_turns: u64,
    /// Dots a quick update should have turned but could not, because they were greys.
    pub blind: u64,
    /// On a panel that cannot turn a dot round: times a dot was asked to turn on its way
    /// and had to arrive first.
    pub waited: u64,
    /// Dots asked to turn while they were still on their way: turned round before they
    /// had arrived, so that what they were asked to be before was never shown whole.
    pub turned_round: u64,
    /// Dots driven a little further by a top-up ([`Mode::TopUp`]).
    pub top_ups: u64,
}

pub struct SimPanel {
    w: usize,
    h: usize,
    profile: Profile,
    now: u64,
    dots: Vec<Dot>,
    /// When each update on its way lands.
    flights: VecDeque<u64>,
    /// Whether a dot on its way can be turned round where it is.
    turns: bool,
    /// Whether it has [`Mode::Direct`].
    direct: bool,
    /// Whether it has [`Mode::TopUp`].
    top_up: bool,
    ink: Ink,
    wear: Wear,
}

impl SimPanel {
    /// A panel of `w` by `h` dots, all white and at rest.
    pub fn new(w: usize, h: usize, profile: Profile) -> SimPanel {
        let white = Dot {
            from: 255,
            to: 255,
            asked: 255,
            ..Dot::default()
        };
        SimPanel {
            w,
            h,
            profile,
            now: 0,
            dots: vec![white; w * h],
            flights: VecDeque::new(),
            turns: true,
            direct: false,
            top_up: false,
            ink: Ink::default(),
            wear: Wear::default(),
        }
    }

    /// The same panel with a driver that cannot turn a dot round: a dot that is asked
    /// to turn again on its way arrives first, and then starts for what it was last
    /// asked to be. (Many drivers are so: an update that touches dots on their way
    /// waits for them.)
    pub fn without_turning(mut self) -> SimPanel {
        self.turns = false;
        self
    }

    /// The same panel with another ink.
    pub fn with_ink(mut self, ink: Ink) -> SimPanel {
        self.ink = ink;
        self
    }

    /// The shadows on the dots of a rectangle: the sum of what each is off, of 255.
    pub fn shadows_in(&self, r: crate::Rect) -> u64 {
        let mut sum = 0;
        for y in r.y.max(0) as usize..(r.bottom().max(0) as usize).min(self.h) {
            for x in r.x.max(0) as usize..(r.right().max(0) as usize).min(self.w) {
                sum += self.dots[y * self.w + x].short(&self.ink).unsigned_abs() as u64;
            }
        }
        sum
    }

    /// The most a dot is owed now: what it was driven one way only (ms of drive).
    pub fn owed_most(&self) -> u64 {
        (self.dots.iter())
            .map(|d| d.owed.unsigned_abs() as u64)
            .max()
            .unwrap_or(0)
    }

    /// How long the dot that has been owed longest has been, at `now_ms` (ms).
    pub fn owed_longest(&self, now_ms: u64) -> u64 {
        (self.dots.iter())
            .filter(|d| d.owed != 0)
            .map(|d| now_ms.saturating_sub(d.owed_since))
            .max()
            .unwrap_or(0)
    }

    /// How many dots are owed anything now.
    pub fn owed_dots(&self) -> usize {
        self.dots.iter().filter(|d| d.owed != 0).count()
    }

    /// The same panel with a direct mode ([`Mode::Direct`]): a dot turns in half the
    /// quick mode's time ([`Profile::direct_ms`]), from a grey too. Without it the panel
    /// says so ([`Panel::supports`]) and shows such updates as [`Mode::Quick`].
    pub fn with_direct(mut self) -> SimPanel {
        self.direct = true;
        self
    }

    /// The same panel with a top-up ([`Mode::TopUp`]): a dot at rest that a quick mode
    /// left short is driven a little further, in [`Profile::top_up_ms`]. Without it the
    /// panel says so ([`Panel::supports`]) and does nothing with such an update.
    pub fn with_top_up(mut self) -> SimPanel {
        self.top_up = true;
        self
    }

    /// Switch the direct mode on or off while the panel runs (as a panel that has it
    /// only when warm does).
    pub fn set_direct(&mut self, on: bool) {
        self.direct = on;
    }

    /// Switch the top-up on or off while the panel runs.
    pub fn set_top_up(&mut self, on: bool) {
        self.top_up = on;
    }

    /// The time, for the calls that follow (ms).
    pub fn at(&mut self, now_ms: u64) -> &mut SimPanel {
        self.now = self.now.max(now_ms);
        self
    }

    pub fn width(&self) -> usize {
        self.w
    }

    pub fn height(&self) -> usize {
        self.h
    }

    /// What is on the panel at `now_ms`: a byte a dot, 0 black to 255 white.
    pub fn view(&self, now_ms: u64) -> Vec<u8> {
        self.dots.iter().map(|d| d.at(now_ms, &self.ink)).collect()
    }

    /// Whether any dot is still on its way at `now_ms`.
    pub fn busy(&self, now_ms: u64) -> bool {
        self.dots
            .iter()
            .any(|d| now_ms < d.start + d.takes as u64 + d.then.map_or(0, |t| t.2 as u64))
    }

    /// How far the panel is from what it was asked to show, once every dot has come to
    /// rest: the sum of its shadows, in dots of full black.
    pub fn shadows(&self) -> u64 {
        self.dots
            .iter()
            .map(|d| d.short(&self.ink).unsigned_abs() as u64)
            .sum::<u64>()
            / 255
    }

    /// Updates on their way at the panel's time.
    pub fn in_flight(&mut self) -> usize {
        while self.flights.front().is_some_and(|t| *t <= self.now) {
            self.flights.pop_front();
        }
        self.flights.len()
    }

    pub fn wear(&self) -> Wear {
        self.wear
    }

    pub fn take_wear(&mut self) -> Wear {
        core::mem::take(&mut self.wear)
    }
}

impl Panel for SimPanel {
    fn present(&mut self, frame: &Frame, updates: &[Update]) -> Result<(), Refused> {
        if self.in_flight() + updates.len() > self.profile.max_updates {
            self.wear.refused += 1;
            return Err(Refused::Full);
        }
        let (now, p) = (self.now, self.profile);
        let (quick, grey) = (p.quick_ms as u16, p.grey_ms as u16);
        for u in updates {
            let r = u.rect.intersect(&crate::Rect::new(
                0,
                0,
                self.w.min(frame.width) as u32,
                self.h.min(frame.height) as u32,
            ));
            let mode = if u.mode == Mode::Direct && !self.direct {
                Mode::Quick
            } else {
                u.mode
            };
            let takes = match mode {
                Mode::Quick => quick,
                Mode::Direct => p.direct_ms as u16,
                Mode::Quick4 => quick + quick / 4,
                Mode::Mono => quick + quick / 2,
                Mode::Grey => grey,
                Mode::Flash => grey + grey / 3,
                Mode::TopUp if !self.top_up => continue,
                Mode::TopUp => p.top_up_ms as u16,
            };
            for y in r.y as usize..r.bottom() as usize {
                for x in r.x as usize..r.right() as usize {
                    let d = &mut self.dots[y * self.w + x];
                    d.arrive(now, &mut self.wear, &self.ink);
                    let new = frame.pixels[y * frame.width + x];
                    // The modes of two levels show black or white; the grey ones, the
                    // panel's sixteen greys.
                    let new = match mode {
                        Mode::Quick | Mode::Direct | Mode::Mono | Mode::TopUp => {
                            (new >= 128) as u8 * 255
                        }
                        Mode::Quick4 => ((new as u16 + 42) / 85 * 85) as u8,
                        Mode::Grey | Mode::Flash => new / 17 * 17,
                    };
                    if !self.turns && mode != Mode::TopUp && now < d.start + d.takes as u64 {
                        // It cannot be turned round: what is asked of it waits until it
                        // has arrived (the last asked counts).
                        d.then = Some((new, mode, takes));
                        self.wear.waited += 1;
                        continue;
                    }
                    d.drive(new, mode, takes, now, &mut self.wear, &self.ink);
                }
            }
            self.flights.push_back(now + takes as u64);
        }
        self.flights.make_contiguous().sort_unstable();
        self.wear.calls += 1;
        self.wear.updates += updates.len() as u64;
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
        self.ink.grey_cleans
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Canvas, Ink, Rect};

    fn all(mode: Mode) -> [Update; 1] {
        [Update {
            rect: Rect::new(0, 0, 40, 30),
            mode,
        }]
    }

    #[test]
    fn the_direct_mode_takes_half_the_time_and_drives_from_greys() {
        let (p, mut c) = setup();
        let mut p = p.with_direct();
        assert!(p.supports(Mode::Direct) && Profile::default().direct_ms == 60);
        c.fill(Ink::Black);
        p.at(0).present(&c.frame(), &all(Mode::Direct)).unwrap();
        // Half way after 30 ms, there after 60 (a shadow apart), where quick needs 120.
        assert!((120..136).contains(&p.view(30)[0]), "{}", p.view(30)[0]);
        assert!(p.view(60)[0] <= SHADOW as u8 && !p.busy(60) && p.busy(59));
        assert_eq!(p.wear().direct_turns, 40 * 30);
        // From greys, which the quick mode is blind to.
        c.fill(Ink::Grey(0x80));
        p.at(1000).present(&c.frame(), &all(Mode::Grey)).unwrap();
        c.fill(Ink::Black);
        p.at(2000).present(&c.frame(), &all(Mode::Direct)).unwrap();
        assert_eq!(p.wear().blind, 0);
        assert!(p.view(2100)[0] < 40);
    }

    #[test]
    fn a_panel_without_the_direct_mode_shows_it_as_quick() {
        let (mut p, mut c) = setup();
        assert!(!p.supports(Mode::Direct) && p.supports(Mode::Quick));
        c.fill(Ink::Black);
        p.at(0).present(&c.frame(), &all(Mode::Direct)).unwrap();
        assert!(p.busy(100) && !p.busy(120));
        assert_eq!((p.wear().direct_turns, p.wear().quick_turns), (0, 1200));
        p.set_direct(true);
        assert!(p.supports(Mode::Direct));
    }

    fn setup() -> (SimPanel, Canvas) {
        let mut c = Canvas::new(40, 30);
        c.fill(Ink::White);
        (SimPanel::new(40, 30, Profile::default()), c)
    }

    #[test]
    fn a_dot_takes_its_time_and_turns_round_on_the_way() {
        let (mut p, mut c) = setup();
        c.rect(Rect::new(0, 0, 10, 10), Ink::Black);
        p.at(0).present(&c.frame(), &all(Mode::Quick)).unwrap();
        assert_eq!(p.view(0)[0], 255);
        let half = p.view(60)[0];
        assert!((100..160).contains(&half), "half way: {half}");
        assert!(p.busy(60) && !p.busy(120));
        assert_eq!(
            p.view(120)[0],
            SHADOW as u8,
            "black, but for a shadow of the white it was"
        );
        assert_eq!(
            p.view(120)[39],
            255,
            "a dot that was not to change was not driven"
        );
        assert_eq!(p.wear().quick_turns, 100);
        // Asked to be white again on the way: it turns round from where it is.
        c.fill(Ink::White);
        p.at(180).present(&c.frame(), &all(Mode::Quick)).unwrap();
        c.rect(Rect::new(0, 0, 10, 10), Ink::Black);
        p.at(200).present(&c.frame(), &all(Mode::Quick)).unwrap();
        let (a, b) = (p.view(200)[0], p.view(230)[0]);
        assert!(a > 20 && b < a, "{a} then {b}");
    }

    #[test]
    fn quick_turns_leave_shadows_that_a_grey_update_lifts_and_a_flash_clears() {
        let (mut p, mut c) = setup();
        for k in 0..6u64 {
            c.fill(if k % 2 == 0 { Ink::Black } else { Ink::White });
            p.at(k * 200)
                .present(&c.frame(), &all(Mode::Quick))
                .unwrap();
        }
        // White again, each dot having been turned to black three times.
        assert!(
            p.view(2000)[0] == 255 && p.shadows() == 0,
            "turns there and back cancel"
        );
        c.fill(Ink::Black);
        p.at(2000).present(&c.frame(), &all(Mode::Quick)).unwrap();
        let rough = p.shadows();
        assert!(rough > 0 && p.view(3000)[0] > 0, "not quite black");
        // A grey mode drives a dot only where it is asked to change; a flash drives all.
        p.at(3000).present(&c.frame(), &all(Mode::Grey)).unwrap();
        assert_eq!(p.shadows(), rough);
        p.at(4000).present(&c.frame(), &all(Mode::Flash)).unwrap();
        let mid = p.view(4000 + 300)[0];
        assert!(mid > 100, "by way of white: {mid}");
        assert_eq!((p.shadows(), p.view(5000)[0]), (0, 0));
    }

    #[test]
    fn the_quick_mode_does_not_drive_a_dot_from_a_grey() {
        let (mut p, mut c) = setup();
        c.fill(Ink::Grey(136));
        p.at(0).present(&c.frame(), &all(Mode::Grey)).unwrap();
        assert_eq!(p.view(1000)[0], 136);
        c.fill(Ink::Black);
        p.at(1000).present(&c.frame(), &all(Mode::Quick)).unwrap();
        assert_eq!(p.view(2000)[0], 136, "left as it was");
        assert_eq!(p.wear().blind, 1200);
        p.at(2000).present(&c.frame(), &all(Mode::Mono)).unwrap();
        assert!(p.view(3000)[0] < 20);
    }

    #[test]
    fn a_panel_that_cannot_turn_a_dot_round_lets_it_arrive_first() {
        let mut c = Canvas::new(40, 30);
        c.fill(Ink::Black);
        let mut p = SimPanel::new(40, 30, Profile::default()).without_turning();
        p.at(0).present(&c.frame(), &all(Mode::Quick)).unwrap();
        // White again a third of the way: it goes on to black first.
        c.fill(Ink::White);
        p.at(40).present(&c.frame(), &all(Mode::Quick)).unwrap();
        assert!(p.view(100)[0] < p.view(40)[0], "still on its way to black");
        assert!(p.view(120)[0] < 20 && p.busy(120));
        assert!(p.view(180)[0] > p.view(120)[0], "then back");
        assert_eq!(p.view(240)[0], 255);
        assert!(!p.busy(240));
        let w = p.wear();
        assert_eq!((w.turned_round, w.waited, w.quick_turns), (0, 1200, 1200));
    }

    #[test]
    fn the_panel_is_full_when_too_much_is_on_its_way() {
        let (mut p, mut c) = setup();
        let many: Vec<Update> = (0..40)
            .map(|k| Update {
                rect: Rect::new(k, 0, 1, 1),
                mode: Mode::Quick,
            })
            .collect();
        c.fill(Ink::Black);
        p.at(0).present(&c.frame(), &many).unwrap();
        assert_eq!(p.present(&c.frame(), &many), Err(Refused::Full));
        assert_eq!((p.in_flight(), p.wear().refused), (40, 1));
        assert!(
            p.at(120).present(&c.frame(), &many).is_ok(),
            "they have landed"
        );
    }
}
