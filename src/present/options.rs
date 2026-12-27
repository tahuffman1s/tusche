//! How a [`Presenter`](super::Presenter) presents, and what it says it did.

#[allow(unused_imports)] // `Panel` for the links of the text.
use crate::panel::{Mode, Panel, Profile};
use crate::tiles::Join;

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
    /// How long a dot takes to turn in the quick mode (ms; less is taken while the
    /// picture goes direct, [`Options::direct_percent`]): a tile sent again sooner has turned dots on their way.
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
    /// How long a dot takes to turn in the quick mode (ms; less is taken while the
    /// picture goes direct, [`Options::direct_percent`]). A tile is topped up when it has stood this long, so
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
    /// [`Options::by_speed`]): [`Options::direct_percent`] of it. On by default; a panel
    /// says it has the mode only when it does, so this costs nothing elsewhere. Not with
    /// [`Mode::Quick4`].
    pub direct: bool,
    /// What a direct turn takes of a quick one, in percent: 50 unless the panel's
    /// profile says otherwise ([`Options::with_profile`]). Wherever a time below is
    /// "how long a dot takes to turn in the quick mode", this share of it is taken while
    /// the picture goes direct.
    pub direct_percent: u8,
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
            direct_percent: 50,
            top_up: None,
        }
    }
}

impl Options {
    /// The same way of presenting with a panel's times in it: every time that is one of
    /// the panel's (how long a dot takes to turn, quick and direct; how long a top-up and
    /// a clean-up keep the panel busy) is set from `p`, wherever the part that has it is
    /// switched on. Thresholds, weights and what is switched on are kept.
    ///
    /// For a program that knows its panel, and for one that runs long: a panel is slower
    /// when it is cold, so ask the driver now and then and give the presenter what is
    /// made of the answer.
    ///
    /// ```
    /// use tusche::present::{Options, Presenter, Rest, TopUp};
    /// use tusche::{Pace, Profile, Rect};
    /// let area = Rect::new(0, 0, 400, 300);
    /// let warm = Profile::of_frames(85, 36, 60, 64);
    /// let opts = Options { rest: Some(Rest::default()), top_up: Some(TopUp::default()), ..Options::default() };
    /// let mut show = Presenter::new(area, 20, Pace::of(&warm), opts.with_profile(&warm));
    /// // Later the driver says its modes take longer:
    /// let cold = Profile::of_frames(85, 48, 80, 64);
    /// show.set_pace(Pace::of(&cold));
    /// show.set_options(show.options().with_profile(&cold));
    /// assert_eq!(show.options().top_up.unwrap().turn_ms, 564);
    /// ```
    pub fn with_profile(mut self, p: &Profile) -> Options {
        self.direct_percent = (p.direct_ms * 100 / p.quick_ms.max(1)).clamp(1, 100) as u8;
        if let Some(rest) = &mut self.rest {
            // Twice the mode's time, as the default is of the default panel: a clean-up
            // is counted in flight with room to spare.
            rest.grey_ms = 2 * p.grey_ms;
            if let Some(foresee) = &mut rest.foresee {
                foresee.turn_ms = p.quick_ms;
            }
        }
        if let Some(ms) = &mut self.per_dot {
            *ms = p.quick_ms;
        }
        if let Some(speed) = &mut self.by_speed {
            speed.dot_ms = p.quick_ms;
        }
        if let Some(top) = &mut self.top_up {
            top.turn_ms = p.quick_ms;
            top.takes_ms = p.top_up_ms;
        }
        self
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
    /// The panel failed ([`Refused::Failed`](crate::panel::Refused)); what was due is
    /// owed and will be tried again, as when it is full, but a panel that fails may go on
    /// failing: a program sees it here and can stop.
    Failed,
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
    /// Calls the panel refused, for whatever reason.
    pub refused: u64,
    /// Those of them it refused because it failed, not because it was full.
    pub failed: u64,
    /// Clean-ups at rest.
    pub rests: u64,
    /// Tiles at rest that were not cleaned: no shadow was foreseen on them, or the
    /// panel's grey mode would have driven none of their dots
    /// ([`Panel::cleans_unchanged`]).
    pub spared: u64,
    /// Tiles topped up ([`Options::top_up`]).
    pub topped: u64,
}
