# What changed

Every version of Tusche, the newest first. A version whose first two numbers change may
ask something of a program that uses it; what, is under "Moving to" or "Changed".

## 0.5.1

- **A panel for a real device**: `backend::eros::ErosPanel` (feature `eros`, Linux), the
  e-ink driver of eros through its frame buffer. Every kind of update goes out as the
  driver's waveform for it, what moves with the flag that turns a dot round on its way;
  a driver without room is `Refused::Full` and any other error `Refused::Failed`, kept to
  be asked for (`take_failure`); a kernel before the flag, the direct mode or the top-up
  is sent without, once it has refused. `profile()` is the driver's own frames as a
  `Profile` (ask again with `refresh()` as the panel cools). The device is a trait
  (`backend::eros::Device`), so a program's tests can stand in for it, as this crate's
  do: **it has not been run on a device.**
- eros's driver has a top-up now (`EROS_WF_TOPUP`, off as it comes: its sysfs `top_up`),
  made as `docs/top-up.md` says. A top-up's part of the frame is not copied to the
  driver, which holds every dot against the picture it was last asked to show.

Nothing changes for a program that does not ask for the feature.

## 0.5.0

A panel's own times, a panel that fails, and the housekeeping of a crate others build on.

### Changed (a program that uses the crate has something to do)

- **`Panel::present` answers `Result<(), Refused>`**, not `Result<(), Full>`. `Refused` is
  `Full` (the same again in a moment, as before) or `Failed` (no power, too cold, a fault:
  not for want of room). A presenter owes what was due either way, but says which it was:
  `Flush::Failed` beside `Flush::Full`, and `Stats::failed` counts them. A panel that
  answered `Err(Full)` answers `Err(Refused::Full)`; one that turned every error of its
  device into `Full` can now say `Refused::Failed`, and its program can stop asking.
- **`Profile` has the times of the direct mode and of a top-up as fields** (`direct_ms`,
  `top_up_ms`), where it had methods that took them to be a half and a quarter of the quick
  mode. They are still that where nothing else is said (`Profile::new`,
  `Profile::of_frames`, `Profile::default`), and a driver that knows says so:
  `with_direct_frames`, `with_top_up_frames`, `with_direct_ms`, `with_top_up_ms`. (eros's
  top-up would be 12 frames of a quick mode's 36: a third.) `p.direct_ms()` becomes
  `p.direct_ms`; a `Profile { .. }` written out needs the two fields, or `Profile::new`.
- **`Options` has a new field, `direct_percent`**: what a direct turn takes of a quick one,
  where it was always taken to be half. Nothing to do where options are made with
  `..Options::default()`.
- `Stats` and `Recorder` have a new field each (`failed`, `failing`).

### New

- **`Options::with_profile`** puts a panel's times into a way of presenting (how long a
  dot takes to turn, quick and direct; how long a top-up and a clean-up keep the panel
  busy), and **`Presenter::set_pace`** changes the pace of a presenter that is running;
  `Presenter::options` says how it presents now. Together they are for a panel whose times
  change as it cools: ask the driver now and then, and give the presenter what is made of
  the answer. The default options are those of the default panel, as before.
- `Refused` is an error (`core::error::Error`, `Display`).
- `benches/looks.rs`: what runs at every look, timed with the standard library alone
  (`cargo bench`; `-- --save name` and `-- --against name` compare two states of the code
  and end in an error when something is more than a quarter slower).
- `tests/mangled.rs` reads thousands of damaged BDF, PSF, gzip and TrueType fonts, and
  `fuzz/` has the same readers for `cargo fuzz`.
- `docs/backends.md`: how to put a device behind `Panel`.

### Mended

- **A BDF font with absurd numbers stopped the program** (an overflow where a letter was
  put or the next one followed; found by the damaged fonts). A font file whose letters
  stand more than 4096 dots off, or that is higher than that, is now refused as not a
  font, whatever its format.
- **Many scattered tiles took long to gather into rectangles**: the joining looked at
  every pair of rectangles before every joining, the cube of their number. It now keeps
  each rectangle's nearest: 1,000 scattered tiles of 2,400 took 31 thousandths of a second
  and take 1.4, and the rectangles are the same ones (compared on 3,000 made-up lists).

### Housekeeping

- The crate says which Rust it needs (`rust-version`: 1.87), and the check builds it with
  that one too. Lints are errors in the check.
- `present` is five files where it was one of 1,800 lines; nothing in it has moved for
  those who use it.
- What changed in each version is here and no longer in the README.

## 0.4.0

For the shadows that what moves leaves behind it at sixty looks a second:

- **A top-up** (`Mode::TopUp`, `Options::top_up`). A tile whose dots have arrived and on
  which a shadow is foreseen is driven a little further towards what it is, while the rest
  of the picture goes on moving, in the same call as what goes out quick. With
  `TopUp::moving`, a tile that keeps changing too. A panel says whether it has the mode
  (`Panel::supports`); only the simulated panel has it so far (`SimPanel::with_top_up`).
  What a driver must do for it, and how it would sit in eros's, is in
  [docs/top-up.md](docs/top-up.md): a dot is topped up once between two turns, and what
  that drives is paid by its next turn, so no dot is owed more than a direct turn and a
  top-up (the simulated panel counts it: `SimPanel::owed_most`).
- **A picture that is drawn again at every look comes to rest.** It did not: every tile
  drawn in counted as a change, so a canvas that is cleared and drawn each time was never
  cleaned. The picture is at rest when nothing of it has gone to the panel for a while.
- **A grey mode that drives only what changes** (`Panel::cleans_unchanged`, which a panel
  may answer no to) is not sent a clean-up of what has not changed: it turned nothing and
  took a place in the driver.
- `ghost::fit` finds what a top-up keeps too; `Profile::of_frames` makes a profile from the
  frames a driver says its modes take.

`examples/sixty.rs` films and measures it (`TUSCHE_RUSHED=6 cargo run --release --example
sixty -- --measure`, an ink that leaves more of a dot turned round on its way; quick
movement, sixty looks a second, shadows in parts of 255 a dot):

| | shadows | from the picture | dots turned |
|---|---|---|---|
| tile by tile | 6.5 | 6.1% | 1.68 million |
| by its speed (`BySpeed`: no dot on its way is turned) | 1.3 | 4.9% | 0.36 million |
| the same on a panel with a direct mode | 1.3 | 4.4% | 0.64 million |
| the same, topped up | 0.6 | 4.4% | 0.53 million |

So what takes the shadows away is not turning a dot round on its way; a top-up halves what
is left. On an ink that leaves no more of a dot turned round (the example as it comes),
tile by tile is as clean as the rest and nearest the picture. All of this is the simulated
panel: what a real one leaves is to be measured (`ghost::fit`).

Also new, and changing nothing that is drawn or sent (the same dots, tiles and updates,
compared over 56 ways of presenting and 6 of drawing):

- Drawing is about three times as fast (`examples/sixty.rs`'s picture: 290 to 103 millionths
  of a second a look). A run of dots is compared and written whole, not tile by tile, and
  a tile that is noted as changed already is not looked at again.
- A flush asks for no memory once its buffers have grown to the picture
  (`tests/alloc.rs` counts). Without a presenter: `tiles::rects_into`, `Sender::step_into`.
- The shadows are counted only on the dots that change (`Ghost::row`).
- Dot by dot keeps two bytes a dot where it kept eight.

### Moving to 0.4

`Mode` may have more kinds in time (`#[non_exhaustive]`), so a `match` over
it needs an arm for the rest; `Weights`, `sim::Ink`, `Options` and `Recorder` have a new
field each (nothing to do where they are made with `..Default::default()`); and
`Rest::still_ms` counts from when a tile last went to the panel, not from when one was
last marked.

## 0.3.1

Where the panel has `Mode::Direct`, what leaves the greys goes in it too. It
went in `Mode::Mono`, so the first change of a picture that had come to rest took three
times as long as the next. A `Panel` that says it has the direct mode must drive a dot from
a grey in it.

## 0.3.0

Cleaning by the shadows foreseen (`Rest::foresee`) and tile by tile
(`Rest::each_tile`: a tile that stands is cleaned while the rest of the picture moves). The
count is kept in parts of the way from black to white, so it means the same on any panel.
It has been tried only on the simulated panel, whose ink can now be set (`sim::Ink`): there
it follows what the panel has on four inks unlike each other, and `ghost::fit` finds an
ink's numbers from what one game left. The simulated ink is of the same form as the count,
so this shows that the bookkeeping is right, not that real ink behaves so.

## 0.2.0

`Mode::Direct`, for a panel whose driver can drive a dot straight to where it
should be and keep count of what it is owed (eros's e-ink driver has such a mode,
`EROS_WF_DIRECT`). A panel says whether it has the mode now (`Panel::supports`), and a
`Presenter` uses it for what moves whenever it does and the quick mode whenever it does
not, asked again at every flush (`Options::direct`, on by default). `Mode` has a new
variant, so a `match` over it needs a new arm: show it as `Quick` where there is no such
mode.

## 0.1.0

Greys as dots, tiles and pacing, drawn out of Inkboy, Inkfiend and Inkblade. What came
between this and 0.2 (the canvas, fonts from files, four greys, `no_std`) is in the
history of the repository.
