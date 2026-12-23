# Tusche

A low-level graphics API for e-ink.

An e-ink panel takes about an eighth of a second to turn a dot, is quick only in black and
white, and accepts a limited number of updates at once. Tusche is the layer between a
program that draws moving pictures and such a panel. It treats every dot that turns as a
cost.

It knows no device: buffers are plain bytes (0 black to 255 white), time is passed in, and
the panel is a trait. The crate has no dependencies (optional ones only: `embedded-graphics-core` for the feature
`embedded-graphics`, `skrifa` and `ab_glyph_rasterizer` for the feature `truetype`).

## Parts

| Module | What it does |
|---|---|
| `pattern` | Greys as black and white dots through a pattern fixed to the screen, so what stands still is the same dots in every picture. Built in: the 4×4 ordered pattern (17 greys), a 5×5 spread pattern (26) and a 3×3 centred one (10); any grid of thresholds can be given. |
| `paint` | A picture of greys scaled onto panel dots through a pattern, at whole or fractional scales, in whole or in parts. |
| `surface` | A picture kept between looks: which tiles changed, and whether a dot really turned. A grey that hardly moved keeps its dots. |
| `canvas` | A screen to draw on: rectangles, stepped boxes, lines, discs, rings, triangles, polygons, sprites and text, in black, white, a grey of dots or a plain grey. Every shape is clipped and notes the tiles in which a dot really changed, so drawing the same thing again sends nothing. |
| `font`, `text` | Letters in square dots: a built-in font, fonts of your own bitmaps, widths and line breaking. |
| `face` | Fonts read from files: BDF, PSF (versions 1 and 2) and, with the feature `truetype`, TrueType and OpenType fitted to the dots and turned into bitmaps at a size, with a smooth version in greys. Letters of any width, each with its own place on the line. |
| `eg` | With the feature `embedded-graphics`: the canvas as a draw target of that crate, for its shapes, fonts and pictures. |
| `tiles` | The picture cut into tiles, and changed tiles gathered into few rectangles. |
| `pace` | Which tiles go to the panel when: small changes at once, touching tiles together, big changes whole, never more than the panel takes, backing off when it is full. |
| `panel` | The `Panel` trait, the four kinds of update (`Quick`, `Mono`, `Grey`, `Flash`) and a `Profile` of a panel's limits. |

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
use tusche::{tiles, Join, Mode, Pace, Pattern, Profile, Sender, Surface, View};

let view = View::scaled(320, 200, 5, 2);            // 2.5 panel dots a dot
let mut surface = Surface::new(view, 8, Pattern::bayer4(), 10);
surface.set_greys(Surface::plain_greys());
let mut sender = Sender::new(surface.grid(), Pace::of(&Profile::default()));
let mut changed = Vec::new();

// At every look at the program's picture:
surface.look(&frame, &mut changed);
changed.iter().for_each(|&i| sender.mark(i));
if let Some(out) = sender.step(now_ms) {
    for (part, mode) in [(&out.leave, Mode::Mono), (&out.tiles, Mode::Quick)] {
        let turned: Vec<usize> = part.iter().copied().filter(|&i| surface.draw(i)).collect();
        let rects = tiles::rects(&turned, surface.grid(), sender.most_rects(now_ms), Join::Runs);
        // blit the tiles into the screen, present `rects` in `mode`, then:
        sender.flying(rects.len(), now_ms);         // or sender.not_sent(&turned, now_ms)
    }
}
```

## Where it comes from

Tusche was drawn out of three programs for [Rosie](https://github.com/tahuffman1s/rosie):
Inkboy (Game Boy), Inkfiend (the Doom engine) and Inkblade (a 3D game made for the panel),
each of which had its own copy of this code. `tests/reference/` keeps their senders and
dots as they were, and `tests/reference.rs` runs them side by side with Tusche on tens of
thousands of made-up pictures: every answer must be the same, step for step.

## Status

0.1: the parts above, tested. Not yet here: a presenter that drives a `Panel` by itself, the clean-up in greys when the picture stands still, and backends for
real devices.

Licence: AGPL-3.0-or-later.
