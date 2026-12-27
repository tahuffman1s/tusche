# Putting a device behind `Panel`

A backend is a type that is a `Panel`: one method that must be written and two that may
be. There are two, both over eros's e-ink driver: `tusche-rosie` in
[rosie-sdk](https://github.com/tahuffman1s/rosie-sdk), which goes through Rosie's display
and runs on the device, and `tusche::backend::eros` in this crate (feature `eros`), which
goes to the driver's frame buffer itself and has so far only been held against a device
made of numbers. This page says what such a type has to get right; `src/backend/eros.rs`
is the page as code.

## The picture and the rectangles

```rust
fn present(&mut self, frame: &Frame, updates: &[Update]) -> Result<(), Refused>;
```

`frame` is the whole screen as it should be, one byte a dot, 0 black to 255 white.
`updates` are the rectangles of it to show now, each in a `Mode`. All of them are taken or
none: a presenter keeps what the panel was last given and would be wrong about half a
call.

A driver with a frame buffer of its own (most of them) copies the rectangles of `frame`
into it and then asks for each to be shown. Copy first and all of them, then ask: an
update that is refused after an earlier one of the same call was taken is the half call
above. Where the driver can refuse, ask it for room before the first (eros: no more than
64 updates in flight), or send the call as one request if it has such a thing.

## The modes

| `Mode` | What it asks | Usual names |
|---|---|---|
| `Quick` | Black and white; only a dot that is black or white now is driven. | A2 |
| `Mono` | Black and white, driving a dot from a grey too. | DU |
| `Quick4` | Four greys, quick. | DU4 |
| `Grey` | The panel's greys, changed dots only, no flash. | GL16, GLR16 |
| `Flash` | The panel's greys, every dot, with a flash. | GC16, a full update |
| `Direct` | As `Quick`, straight to where the dot should be; the driver keeps count of what the dot is owed. | eros's `EROS_WF_DIRECT`; few have one |
| `TopUp` | A dot at rest that a quick mode left short is driven a little further. | none yet: [top-up.md](top-up.md) |

`Mode` may have more kinds in time, so a `match` over it has an arm for the rest: send
what is not known in the quick mode.

`supports` answers for `Direct` and `TopUp` only, and is asked at every flush: say yes
only while the driver really has the mode (eros has its direct mode only with its own
waveform and warm enough). A panel that says it has `Direct` must drive a dot from a grey
in it. Every other mode is taken to be there; a panel without one sends the nearest it
has (`Quick4` as `Quick`, `Mono` as its two-level mode that drives from greys).

`cleans_unchanged` says whether a grey update drives a dot that is as asked already. Many
drivers drive only dots that are asked to change; then answer `false`, and a presenter
does not send a clean-up of what has not changed (it would turn nothing and take a place
in the driver). If the driver has a flag that makes it drive every dot of the rectangle,
`Flash` is where to set it.

## What the panel says back

- `Refused::Full`: the driver has no room now (EBUSY, a queue that is full). The
  presenter sends the same again after a pause that grows.
- `Refused::Failed`: anything else (no power, too cold, a hardware fault, a device that
  is gone). The presenter owes what was due and says `Flush::Failed`; keep what the
  device said in the backend, where the program can ask for it.

Do not wait in `present` for an update to finish. A presenter counts what is in flight
itself, from the times of the panel's `Profile`.

## The panel's times

A `Pace` and the times in `Options` are made from a `Profile`:

```rust
// What the driver says: frames a second, and the frames each mode takes now.
let profile = Profile::of_frames(rate, quick, grey, holds)
    .with_direct_frames(rate, direct);
let mut show = Presenter::new(area, 20, Pace::of(&profile), opts.with_profile(&profile));
```

The times grow as the panel cools. A backend that can ask its driver should let the
program ask again (once a minute is plenty), and the program gives the presenter the
answer: `show.set_pace(Pace::of(&p))` and `show.set_options(show.options().with_profile(&p))`.

## Trying it without the device

`tusche::Recorder` is a panel that keeps what it was sent, and `tusche::SimPanel` one that
shows what an e-ink screen would. A backend's mapping of modes is worth a test against
the first (every `Mode` goes out as the waveform meant; a full driver is `Refused::Full`),
and `tusche-rosie` shows the second used the other way round: what the program sends to
its real display is also played on the simulated panel, to ask what would be seen.

What the simulated panel cannot say is what the real one leaves behind. Fit the count of
shadows to the panel (`ghost::fit`) before trusting `Rest::foresee` or a top-up on it.
