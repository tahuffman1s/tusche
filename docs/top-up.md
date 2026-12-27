# The top-up, and what a driver must do for it

`Mode::TopUp` was the one kind of update Tusche knew that no driver had. This page says
what a panel must do to say that it has the mode (`Panel::supports`), and how it sits in
the driver Tusche is used with, the e-ink driver of eros. It was written from that
driver's own documents and code (`docs/eink-driver.md`, `docs/waveform-own.md`,
`driver/kernel/eros_eink_uapi.h`, as of 2026-12-26), not from a panel: nothing here has
been seen on one.

**Since 2026-12-27 eros's driver has it** (`EROS_WF_TOPUP`, waveform 10), made as the
section "How it would sit in eros's driver" below says, with its tables, its four states
and tests that count every code sent. It is off as the driver comes (sysfs `top_up` 0: an
update that asks for one does nothing, and `frames[10]` of `EROS_IOC_INFO` is 0), because
"What is not known" at the end of this page is still not known. Both panels for the
driver (`tusche-rosie`, and `tusche::backend::eros`) say they have the mode exactly while
`frames[10]` is not 0. Two things came out other than written below: FAST out of a fast
state that was topped up is K - m frames into the end the dot is at and K across (it
ends where any FAST ends, owing nothing, in fewer frames than a FAST), and the driver
reports a direct turn's and a top-up's own frames, since their tables are longer than
those.

## What it is for

The quick modes do not take a dot all the way. Shown once more in greys, the dot is where it
should be, but that takes long and is only done when the picture stands. A top-up is the
small thing that can be done while the picture goes on moving: a dot that has arrived, and
was left short, is driven a few frames further the way it went.

## What Tusche asks of the panel

1. **Only dots that are as the frame has them.** The update names a rectangle of the frame.
   A dot the panel was last asked to make something else is left alone.
2. **Only dots at rest.** A dot that is still being driven is left alone: the top-up does
   not wait for it and is not kept for it. (A request that waited would be driven later,
   when the picture may have changed.)
3. **Only dots a quick mode left short, and once.** A dot that was shown in greys, or that
   was topped up since it last turned, is left alone. So what a top-up adds to a dot is
   bounded by one top-up.
4. **What it drives is owed and paid.** A top-up drives one way only. The panel keeps
   count of it as it does for `Mode::Direct`, and pays it when the dot next turns (that
   turn is as much longer) or is shown in greys. A dot's net drive is then never more than
   one direct turn and one top-up.
5. **It is short.** The panel's profile says how long (`Profile::top_up_ms`, which a
   driver that gives the frames of its modes fills with `Profile::with_top_up_frames`;
   `Options::with_profile` carries it into the presenter). Tusche counts an update in
   flight for that long (`TopUp::takes_ms`) and, dot by dot, asks no dot it drives to turn
   meanwhile.

The simulated panel (`sim`) does exactly this, and counts what each dot is owed
(`SimPanel::owed_most`, `owed_longest`). Tusche's own count of shadows (`ghost`) follows
the same rules dot by dot: on the simulated panel the two agree to the last dot in the
tests (`tests/ghost.rs`).

## How it would sit in eros's driver

eros's own waveform is made from a model: a dot is at a place between black (0) and white
(1), one frame moves it by 1/P (P = 30 frames at 25 degrees), and the two quick modes go
only part of the way, r = 0.6:

- `EROS_WF_FAST` drives K = ceil(r P) = 18 frames the wrong way (into the end the dot is
  at, where nothing moves) and 18 the right way. The dot ends within 1 - r of where it
  should be, in a fast state (1 or 31), owing nothing.
- `EROS_WF_DIRECT` drives only the 18 the right way. The dot ends in the same place, in a
  direct state (3 or 29), owing K frames.

A top-up fits this as one more step of the same kind:

- **Where from.** The fast and the direct states: dots the driver knows to be only near
  black or white. Nothing else is driven, which is rules 1 and 3; a dot in a slot is
  skipped, not queued, which is rule 2.
- **How far.** m = ceil((1 - r) P) = 12 frames at 25 degrees (141 ms) the way the dot went.
  From anywhere in the fast or direct state's interval that reaches the end itself, so the
  place is then known exactly.
- **Where to.** Two more pairs of odd states, which the engine does not use yet: topped
  up from a fast state (black or white at the end, owing m), and topped up from a direct
  state (the same place, owing K + m = 30 frames, one full swing).
- **Out of them.** As out of the direct states: to the other side by FAST or DIRECT, the
  frames owed are part of the way across (from a known end, K + m frames across is a full
  swing: the dot arrives owing nothing, and that turn is m frames longer than a direct
  one, which is rule 4 and what Tusche's `ghost` and `sim` take a turn after a top-up to
  cost); every other mode, the GC16 scheme with the frames owed built into the phase that
  ends at that extreme.
- **The checker** needs nothing new: `charge <state> <frames>` lines for the four states,
  and its rule (net drive = charge of the new state less that of the old) holds as it
  does for 3 and 29.
- **The interface.** A waveform number (`EROS_WF_TOPUP`, 10), answered with `EINVAL` by
  kernels without it; `frames[10]` of `EROS_IOC_INFO` its length, 0 where there is no
  table (another waveform file, colder than 10 degrees), which is what the panel's
  `supports(Mode::TopUp)` would ask.
- **The clean-up** stays as it is: the topped-up states are odd states, so the driver's
  own timer (`fast_clean_ms`, and 10 s at the latest) takes them with the rest. A dot is
  owed a full swing for no longer than a direct dot is owed K now.

What this buys in the model: a dot topped up is at the end, where one left by FAST or
DIRECT may be 40 hundredths of the way short. What it costs: 12 more frames of drive on
that dot, and its next turn 12 frames longer.

## In Rosie's SDK

`tusche-rosie` shows Tusche's modes as the display's waveforms. `Mode` may now have kinds
a panel does not know (`#[non_exhaustive]`), so its `match` needs an arm for the rest.
The display says whether it has a top-up now (`DisplayCaps::top_up`: the driver's
`frames[10]`), `supports` answers that, and a presenter never sends one otherwise. A
top-up's part of the frame is not copied to the driver. Nothing else changes for it: the driver's grey modes clean a dot that is
as asked (the fast and direct states differ from the picture's), which is what
`Panel::cleans_unchanged` says as it comes.

A `Profile` for the display can be made from what the driver says
(`Profile::of_frames(info.frame_rate, info.frames[8], info.frames[3], 64)`, then
`with_direct_frames` and `with_top_up_frames` of `frames[9]` and `frames[10]`): at 25
degrees the quick mode is 36 frames, 423 ms, the direct one 18 and a top-up 12.
`backend::eros::ErosPanel::profile` does this.

## What is not known

- Whether a real dot left by 18 frames is where the model says, and whether 12 more take
  it to the end. The model is linear and without memory; ink is neither.
- What Tusche's weights are for this panel. As they come they are a careful guess for a
  common one; `ghost::fit` finds them from what a panel was measured to show, and what a
  top-up keeps is found from a panel that was topped up.
- Whether a dot topped up and then turned (with `EROS_UPD_TURN`, on its way) comes back
  clean. The simulated panel takes it to lose nothing by it.
- How the panel takes dots that are owed a full swing for up to ten seconds. The direct
  mode's K for that long is already a judgement and not a measurement; this is more of the
  same.
