//! Inkfiend's picture as dots as it was (apps/inkfiend/src/dots.rs), for comparison.
/// The engine's picture.
pub const W: usize = 320;
pub const H: usize = 200;
/// The picture on the panel, in panel dots.
pub const PW: usize = 800;
pub const PH: usize = 500;
/// A tile: 8 by 8 of the game's dots, 20 by 20 of the panel's.
pub const TILE: usize = 8;
pub const PTILE: usize = 20;
pub const COLS: usize = W / TILE;
pub const ROWS: usize = H / TILE;

/// A game dot's grey must move this much for its panel dots to be drawn again.
pub const HYSTERESIS: i32 = 10;

/// The order in which dots turn black as a grey darkens, four by four.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// How much the greys are lifted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    /// The game's own greys.
    Plain,
    Bright,
    Brighter,
    Brightest,
}

impl Light {
    pub const ALL: [Light; 4] = [
        Light::Plain,
        Light::Bright,
        Light::Brighter,
        Light::Brightest,
    ];

    /// The curve: `(y^power - black) / span`, cut to 0..1. The engine's colours are mostly
    /// dark middle greys (half of a typical view is darker than 14 %); shown as they are,
    /// nearly all of the screen was the same checkerboard of dots. Lifted and spread, a
    /// view has black shadows, white lights and the patterns of the walls between them.
    fn curve(self) -> (f32, f32, f32) {
        match self {
            Light::Plain => (1.0, 0.0, 1.0),
            Light::Bright => (0.7, 0.06, 0.5),
            Light::Brighter => (0.6, 0.10, 0.45),
            Light::Brightest => (0.5, 0.12, 0.40),
        }
    }

    pub fn next(self) -> Light {
        let i = Light::ALL.iter().position(|l| *l == self).unwrap_or(0);
        Light::ALL[(i + 1) % Light::ALL.len()]
    }

    pub fn index(self) -> usize {
        Light::ALL.iter().position(|l| *l == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Light {
        Light::ALL[i.min(Light::ALL.len() - 1)]
    }
}

/// The grey (0 black .. 255 white) of each colour of a palette (768 bytes, RGB).
pub fn greys(palette: &[u8], light: Light) -> [u8; 256] {
    let mut out = [0u8; 256];
    let (p, black, span) = light.curve();
    for (i, g) in out.iter_mut().enumerate() {
        let (r, gr, b) = (
            palette[i * 3] as f32,
            palette[i * 3 + 1] as f32,
            palette[i * 3 + 2] as f32,
        );
        // Rec. 601 luma, as the eye ranks the colours.
        let y = (0.299 * r + 0.587 * gr + 0.114 * b) / 255.0;
        *g = ((y.powf(p) - black) / span * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    out
}

/// The panel dots `from .. to` (across or down) show the game dot `i`: 2.5 a dot.
pub fn span(i: usize) -> (usize, usize) {
    (i * 5 / 2, (i + 1) * 5 / 2)
}

/// The game's dot under a panel dot (across or down).
pub fn game_dot(p: usize) -> usize {
    (2 * p + 1) / 5
}

/// The picture as dots, and what changed since it was last drawn.
pub struct Dots {
    /// The game's last picture, palette indices.
    seen: Vec<u8>,
    /// The panel's dots of the picture, 0 or 255, [`PW`] by [`PH`].
    pub dots: Vec<u8>,
    /// The grey each game dot's panel dots were last drawn from.
    drawn: Vec<u8>,
    /// Tiles whose game dots changed since they were last drawn as panel dots.
    changed: [bool; COLS * ROWS],
    greys: [u8; 256],
    /// The step of every panel dot of a tile: its 4 by 4 pattern's threshold.
    steps: [i32; 16],
}

impl Default for Dots {
    fn default() -> Dots {
        let mut steps = [0; 16];
        for (i, s) in steps.iter_mut().enumerate() {
            // The middle of the step, from 8 to 248.
            *s = BAYER[i / 4][i % 4] as i32 * 16 + 8;
        }
        Dots {
            seen: vec![0; W * H],
            dots: vec![255; PW * PH],
            drawn: vec![255; W * H],
            changed: [true; COLS * ROWS],
            greys: [255; 256],
            steps,
        }
    }
}

impl Dots {
    /// New greys (another palette or light): every tile is drawn again.
    pub fn set_greys(&mut self, greys: [u8; 256]) {
        if greys != self.greys {
            self.greys = greys;
            self.changed = [true; COLS * ROWS];
        }
    }

    /// The game's new picture (palette indices, [`W`] by [`H`]). Returns the tiles that
    /// changed in it: they are drawn as dots with [`draw`](Self::draw) when they go out.
    pub fn look(&mut self, frame: &[u8], out: &mut Vec<usize>) {
        out.clear();
        for ty in 0..ROWS {
            let band = ty * TILE * W..(ty + 1) * TILE * W;
            if frame[band.clone()] == self.seen[band.clone()] {
                // Most pictures change in a few places: a whole row of tiles at once.
                out.extend(
                    (0..COLS)
                        .map(|tx| ty * COLS + tx)
                        .filter(|i| self.changed[*i]),
                );
                continue;
            }
            for tx in 0..COLS {
                let i = ty * COLS + tx;
                let differs = (0..TILE).any(|y| {
                    let o = (ty * TILE + y) * W + tx * TILE;
                    frame[o..o + TILE] != self.seen[o..o + TILE]
                });
                if differs {
                    self.changed[i] = true;
                }
                if self.changed[i] {
                    out.push(i);
                }
            }
            self.seen[band.clone()].copy_from_slice(&frame[band]);
        }
    }

    /// Draw tile `i` (of [`COLS`] by [`ROWS`]) as panel dots from the last picture looked
    /// at. Returns whether a dot of it turned.
    pub fn draw(&mut self, i: usize) -> bool {
        self.draw_with(i, HYSTERESIS)
    }

    fn draw_with(&mut self, i: usize, hysteresis: i32) -> bool {
        if !self.changed[i] {
            return false;
        }
        self.changed[i] = false;
        let (tx, ty) = (i % COLS, i / COLS);
        let mut turned = false;
        for gy in ty * TILE..(ty + 1) * TILE {
            let (y0, y1) = span(gy);
            for gx in tx * TILE..(tx + 1) * TILE {
                let at = gy * W + gx;
                let g = self.greys[self.seen[at] as usize];
                // A grey that hardly moved since its dots were drawn keeps them.
                if (g as i32 - self.drawn[at] as i32).abs() < hysteresis {
                    continue;
                }
                self.drawn[at] = g;
                let (x0, x1) = span(gx);
                for py in y0..y1 {
                    let steps = &self.steps[(py % 4) * 4..(py % 4) * 4 + 4];
                    for px in x0..x1 {
                        let new = if (g as i32) < steps[px % 4] { 0 } else { 255 };
                        let dot = &mut self.dots[py * PW + px];
                        if *dot != new {
                            *dot = new;
                            turned = true;
                        }
                    }
                }
            }
        }
        turned
    }

    /// Every tile drawn whole, now, each dot by its grey alone (as from a blank screen).
    pub fn draw_all(&mut self) {
        for i in 0..COLS * ROWS {
            self.changed[i] = true;
            self.draw_with(i, 1);
        }
    }

    /// Whether tile `i` waits to be drawn.
    pub fn pending(&self, i: usize) -> bool {
        self.changed[i]
    }
}
