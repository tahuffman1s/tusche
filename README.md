# Tusche

A low-level graphics API for e-ink.

An e-ink panel takes about an eighth of a second to turn a dot, is quick only in black and
white, and accepts a limited number of updates at once. Tusche is the layer between a
program that draws moving pictures and such a panel. It treats every dot that turns as a
cost.

It knows no device: buffers are plain bytes (0 black to 255 white), time is passed in, and
the panel is a trait. (One panel for a real device comes with it, behind a feature: see
`backend` below.) The crate has no dependencies (optional ones only:
`embedded-graphics-core` for the feature `embedded-graphics`, `skrifa` and
`ab_glyph_rasterizer` for the feature `truetype`, `miniz_oxide` for `gzip`, `libc` for
`eros`).

![A short film of Tusche on its simulated panel](docs/showcase.gif)

The film is drawn by `examples/showcase.rs` on the simulated panel (`sim`): dots on their
way and the quick mode's shadows are part of the picture.

## Parts

| Module | What it does |
|---|---|
| `pattern` | Greys as black and white dots through a pattern fixed to the screen, so what stands still is the same dots in every picture. Built in: the 4×4 ordered pattern (17 greys), a 5×5 spread pattern (26), a 3×3 centred one (10) and blue noise of any size; any grid of thresholds can be given. |
| `paint` | A picture of greys scaled onto panel dots through a pattern, at whole or fractional scales, in whole or in parts. |
| `surface` | A picture kept between looks: which tiles changed, and whether a dot really turned. A grey that hardly moved keeps its dots. |
| `canvas` | A screen to draw on: rectangles, stepped boxes, lines, discs, rings, triangles, polygons, sprites and text, in black, white, a grey of dots or a plain grey. Every shape is clipped and notes the tiles in which a dot really changed, so drawing the same thing again sends nothing. |
| `font`, `text` | Letters in square dots: a built-in font, fonts of your own bitmaps, widths and line breaking. |
| `face` | Fonts read from files: BDF, PSF (versions 1 and 2) and, with the feature `truetype`, TrueType and OpenType fitted to the dots and turned into bitmaps at a size, with a smooth version in greys. Letters of any width, each with its own place on the line. |
| `eg` | With the feature `embedded-graphics`: the canvas as a draw target of that crate, for its shapes, fonts and pictures. |
| `tiles` | The picture cut into tiles, and changed tiles gathered into few rectangles. |
| `pace` | Which tiles go to the panel when: small changes at once, touching tiles together, big changes whole, never more than the panel takes, backing off when it is full. |
| `present` | Also: what moves goes in the panel's direct mode while it has one, by itself; sixty looks a second, tile by tile, dot by dot or by how fast the picture moves; a quick mode of four greys. The loop that joins them: what is due is drawn, gathered into rectangles and given to the panel; a tile that is as the panel has it is not sent; what the panel refuses is sent again; and when the picture stands still it can be shown once more in greys, which takes the quick mode's shadows away. Counts what went out. |
| `ghost` | Shadows foreseen: a count, dot by dot, of what the quick modes have left on the panel, so that a picture is cleaned only where a shadow would be seen. The same count says where a top-up is worth sending while the picture moves. Its weights are careful guesses until fitted to a panel (`ghost::fit`). |
| `sim` | A panel made of numbers: dots that take time to turn, a quick mode that is blind to greys and leaves shadows, a direct mode of half its time, a top-up, what each dot is owed, a driver that fills up. For tests and measurements without a device. |
| `backend` | Panels for real devices. With the feature `eros`: the e-ink driver of [eros](https://github.com/tahuffman1s/eros) through its frame buffer (`backend::eros::ErosPanel`), with the driver's own times as a `Profile`. Not run on a device yet. |
| `panel` | The `Panel` trait, the kinds of update (`Quick`, `Direct`, `Quick4`, `Mono`, `Grey`, `Flash`, `TopUp`) and a `Profile` of a panel's limits, which can be made from what a driver says of its modes. |

![Shapes and letters drawn by the example](docs/shapes.png)

`cargo run --example shapes -- shapes.pgm` draws the picture above.

![The built-in font and fonts read from BDF, PSF and TrueType files](docs/fonts.png)

`cargo run --all-features --example fonts -- fonts.pgm a.bdf b.psf c.ttf:22` draws a line in
each font given. For a TrueType font, the second line is the same face with smooth edges
in the panel's sixteen greys (`Canvas::print_smooth`), for text that stands still.

![Letters as drawn, and fitted to the dots](docs/hinting.png)

TrueType letters are fitted to the dots (hinted) before they are cut to black and white:
stems are whole dots wide and stand on whole dots. The font's own instructions are used
where they do the work, and the fitting is worked out from the letters' shapes where they
do not. A stroke thinner than a dot is kept one dot wide all along, and the dot of an i
stays apart from its stem. `cargo run --features truetype --example hinting -- out.pgm
font.ttf:13` draws a font both ways (above, at twice its size).

## A sketch

```rust
use tusche::present::{Options, Presenter};
use tusche::{Canvas, Ink, Pace, Rect};

let area = Rect::new(0, 0, 800, 600);
let mut canvas = Canvas::new(800, 600);
canvas.set_tiles(area, 20);
let mut show = Presenter::new(area, 20, Pace::default(), Options::default());

// At every look: draw the picture, then send what is due of it.
canvas.fill(Ink::White);
canvas.disc(x, y, 30, Ink::Black);
show.flush_canvas(now_ms, &mut panel, &mut canvas);
```

`panel` is anything that is a `Panel`: one method that takes the screen and a list of
rectangles, each in a mode. A program with a picture of its own (an emulator, a
3D view) gives it to a `Surface` and has the presenter ask for the tiles that are due
(`Presenter::flush`).

## Where it comes from

Tusche was drawn out of three programs for [Rosie](https://github.com/tahuffman1s/rosie):
Inkboy (Game Boy), Inkfiend (the Doom engine) and Inkblade (a 3D game made for the panel),
each of which had its own copy of this code. `tests/reference/` keeps their senders and
dots as they were, and `tests/reference.rs` runs them side by side with Tusche on tens of
thousands of made-up pictures: every answer must be the same, step for step. Inkfiend's
whole loop, from the game's picture to what the panel is given, is run against the
presenter in the same way.

## Status

0.5: the parts above, tested. What changed in each version, and what a program has to do
to move to it, is in [CHANGELOG.md](CHANGELOG.md).

Not yet here:

- **A backend that was run on its device.** `backend::eros` (0.5.1) drives eros's e-ink
  driver directly; its calls are the ones `tusche-rosie` in
  [rosie-sdk](https://github.com/tahuffman1s/rosie-sdk) makes on the device every day
  through Rosie's display, but the type itself has only been held against a device made
  of numbers. [docs/backends.md](docs/backends.md) says how another is written.
- **A panel that was measured.** The count of shadows (`ghost`) has only been held against
  the simulated panel, whose ink is of the same form as the count: that shows the
  bookkeeping is right, not that real ink behaves so. Its weights are careful guesses
  until fitted to what a panel leaves (`ghost::fit`).
- **A top-up that was seen.** eros's driver has one now (`EROS_WF_TOPUP`), made as
  [docs/top-up.md](docs/top-up.md) says, and off until it has been watched on the panel
  (its sysfs `top_up`); both panels for it say they have the mode only while the driver
  does.
- Colour, and panels without greys.

What the shadows cost, on the simulated panel (`TUSCHE_RUSHED=6 cargo run --release
--example sixty -- --measure`, an ink that leaves more of a dot turned round on its way;
quick movement, sixty looks a second, shadows in parts of 255 a dot):

| | shadows | from the picture | dots turned |
|---|---|---|---|
| tile by tile | 6.5 | 6.1% | 1.68 million |
| by its speed (`BySpeed`: no dot on its way is turned) | 1.3 | 4.9% | 0.36 million |
| the same on a panel with a direct mode | 1.3 | 4.4% | 0.64 million |
| the same, topped up | 0.6 | 4.4% | 0.53 million |

What takes the shadows away is not turning a dot round on its way; a top-up halves what
is left. On an ink that leaves no more of a dot turned round (the example as it comes),
tile by tile is as clean as the rest and nearest the picture.

`cargo bench` times what runs at every look (drawing, a flush in three ways of
presenting, painting, gathering tiles), for comparing before and after a change.

Rust 1.87 or newer for the crate itself; a feature that brings a dependency in needs what
that needs.

Features: `std` (on unless turned off; without it the crate needs only `alloc` and builds
for microcontrollers, less outline fonts, packed fonts and the making of blue noise),
`truetype`, `gzip` (PSF fonts packed with gzip), `embedded-graphics`, `eros` (the panel
for eros's driver; Linux).

Every push to `main` is checked (format, lints as errors, tests with and without
features, a build without the standard library and one with the oldest Rust the crate
says it needs). A push that raises the version in `Cargo.toml` is tagged
`v<version>` with a release of that name.

Licence: AGPL-3.0-or-later.
