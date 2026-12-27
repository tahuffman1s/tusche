# Tusche

A low-level graphics API for e-ink.

An e-ink panel takes about an eighth of a second to turn a dot, is quick only in black and
white, and accepts a limited number of updates at once. Tusche is the layer between a
program that draws moving pictures and such a panel. It treats every dot that turns as a
cost.

It knows no device: buffers are plain bytes (0 black to 255 white), time is passed in, and
the panel is a trait. The crate has no dependencies (optional ones only: `embedded-graphics-core` for the feature
`embedded-graphics`, `skrifa` and `ab_glyph_rasterizer` for the feature `truetype`).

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
| `sim` | A panel made of numbers: dots that take time to turn, a quick mode that is blind to greys and leaves shadows, a direct mode of half its time, a driver that fills up. For tests and measurements without a device. |
| `panel` | The `Panel` trait, the kinds of update (`Quick`, `Direct`, `Quick4`, `Mono`, `Grey`, `Flash`, `TopUp`) and a `Profile` of a panel's limits. |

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
rectangles, each in one of four modes. A program with a picture of its own (an emulator, a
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

0.3: the parts above, tested. Not yet here: backends for real devices.

Not yet released: a top-up (`Mode::TopUp`, `Options::top_up`), for the shadows that what
moves leaves behind it while the picture goes on moving. A tile whose dots have arrived
and on which a shadow is foreseen is driven a little further towards what it is; no dot
changes, so it takes a quarter of a quick turn and nothing waits for it. A panel says
whether it has the mode (`Panel::supports`); only the simulated panel has it so far
(`SimPanel::with_top_up`), where sixty looks a second of `examples/sixty.rs` on an ink that
leaves more of a dot turned round on its way keep a fifth of their shadows tile by tile
(12.1 parts of 255 a dot down to 2.7, and 1.9 where the panel goes direct). No device's
driver has such a mode yet, and what a real top-up takes away is not measured. `Mode` has a
new variant, and `Weights`, `sim::Ink`, `Options` and `Recorder` a new field each.

Also not yet released, and changing nothing that is drawn or sent (the same dots, tiles
and updates as before, compared over 56 ways of presenting and 6 of drawing):

- Drawing is about three times as fast (`examples/sixty.rs`'s picture: 290 to 103 millionths
  of a second a look). A run of dots is compared and written whole, not tile by tile, and
  a tile that is noted as changed already is not looked at again.
- A flush asks for no memory once its buffers have grown to the picture
  (`tests/alloc.rs` counts). Without a presenter: `tiles::rects_into`, `Sender::step_into`.
- The shadows are counted only on the dots that change (`Ghost::row`): a flush that
  foresees them takes a quarter less time.
- Dot by dot keeps two bytes a dot where it kept eight.

Measured on the simulated panel with an ink that leaves more of a dot turned round on its
way, sixty looks a second: by its speed (`BySpeed`, no dot on its way turned) with direct
and a top-up leaves 0.8 parts of 255 a dot and is 4.1% from the picture for 1.2 million
turns; tile by tile with the same leaves 1.9 and is 3.9% off for 3.3 million.

New in 0.3.1: where the panel has `Mode::Direct`, what leaves the greys goes in it too. It
went in `Mode::Mono`, so the first change of a picture that had come to rest took three
times as long as the next. A `Panel` that says it has the direct mode must drive a dot from
a grey in it.

New in 0.3: cleaning by the shadows foreseen (`Rest::foresee`) and tile by tile
(`Rest::each_tile`: a tile that stands is cleaned while the rest of the picture moves). The
count is kept in parts of the way from black to white, so it means the same on any panel.
It has been tried only on the simulated panel, whose ink can now be set (`sim::Ink`): there
it follows what the panel has on four inks unlike each other, and `ghost::fit` finds an
ink's numbers from what one game left. The simulated ink is of the same form as the count,
so this shows that the bookkeeping is right, not that real ink behaves so.

New in 0.2: `Mode::Direct`, for a panel whose driver can drive a dot straight to where it
should be and keep count of what it is owed (eros's e-ink driver has such a mode,
`EROS_WF_DIRECT`). A panel says whether it has the mode now (`Panel::supports`), and a
`Presenter` uses it for what moves whenever it does and the quick mode whenever it does
not, asked again at every flush (`Options::direct`, on by default). `Mode` has a new
variant, so a `match` over it needs a new arm: show it as `Quick` where there is no such
mode.

Features: `std` (on unless turned off; without it the crate needs only `alloc` and builds
for microcontrollers, less outline fonts, packed fonts and the making of blue noise),
`truetype`, `gzip` (PSF fonts packed with gzip), `embedded-graphics`.

Every push to `main` is checked (format, lints, tests with and without features, a build
without the standard library). A push that raises the version in `Cargo.toml` is tagged
`v<version>` with a release of that name.

Licence: AGPL-3.0-or-later.
