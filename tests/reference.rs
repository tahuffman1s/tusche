//! Tusche against what it replaces: the senders and the dots of the three programs it was
//! drawn out of, kept here as they were (`reference/`), are run side by side with Tusche
//! on the same made-up pictures. Every answer must be the same, step for step.

#![allow(dead_code, clippy::all)]

#[path = "reference/inkblade.rs"]
mod inkblade;
#[path = "reference/inkboy.rs"]
mod inkboy;
#[path = "reference/inkfiend.rs"]
mod inkfiend;
#[path = "reference/inkfiend_dots.rs"]
mod inkfiend_dots;

use tusche::tiles::{rects, Join};
use tusche::{Cells, Grid, Leave, Pace, Pattern, Sender, Surface, View};

/// Made-up numbers, the same every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> usize {
        (self.next() % n) as usize
    }
    fn one_in(&mut self, n: u64) -> bool {
        self.next() % n == 0
    }
}

/// Tiles that change at a look: nothing, a few, a thing that moves, much, or everything.
fn changes(rng: &mut Rng, grid: Grid, look: usize) -> Vec<usize> {
    let n = grid.len();
    let mut out = Vec::new();
    match rng.below(12) {
        0 | 1 => {}
        2..=4 => (0..1 + rng.below(4)).for_each(|_| out.push(rng.below(n as u64))),
        5..=8 => {
            // A figure of two by three tiles, walking.
            let (col, row) = (
                look / 3 % (grid.cols - 2),
                (look / 40 * 5 + 3) % (grid.rows - 3),
            );
            for r in row..row + 3 {
                out.extend([r * grid.cols + col, r * grid.cols + col + 1]);
            }
        }
        9 | 10 => {
            // A band of the picture, and a few tiles elsewhere.
            let from = rng.below(grid.rows as u64 / 2);
            out.extend(from * grid.cols..(from + grid.rows * 2 / 5) * grid.cols);
            (0..rng.below(20)).for_each(|_| out.push(rng.below(n as u64)));
        }
        _ => out.extend(0..n),
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn later(rng: &mut Rng, now: u64) -> u64 {
    now + if rng.one_in(60) {
        400 + rng.below(1800) as u64
    } else {
        rng.below(55) as u64
    }
}

fn tuple(c: &Cells) -> (usize, usize, usize, usize) {
    (c.col, c.row, c.cols, c.rows)
}

const LOOKS: usize = 20_000;

/// As the programs do: only tiles in which a dot turned go on.
fn turned(rng: &mut Rng, tiles: &[usize]) -> Vec<usize> {
    if tiles.len() > 40 {
        let skip = rng.below(tiles.len() as u64 * 2);
        return tiles
            .iter()
            .copied()
            .enumerate()
            .filter(|(k, _)| *k != skip)
            .map(|(_, i)| i)
            .collect();
    }
    tiles.iter().copied().filter(|_| !rng.one_in(5)).collect()
}

#[test]
fn the_sender_is_inkfiends() {
    use inkfiend as old;
    let grid = Grid::new(old::COLS, old::ROWS);
    let pace = Pace {
        gap_ms: 120,
        big_percent: 30,
        settle_ms: None,
        max_in_flight: 32,
        flight_ms: 300,
        backoff_ms: 80,
        backoff_most_ms: 640,
        max_rects: 6,
        leave: Leave::First,
    };
    let (mut a, mut b) = (old::Sender::default(), Sender::new(grid, pace));
    let mut rng = Rng(0x1234_5678_9abc_def1);
    let (mut now, mut sent) = (0u64, 0usize);
    for look in 0..LOOKS {
        now = later(&mut rng, now);
        if rng.one_in(900) {
            a.redrawn();
            b.redrawn();
        }
        for i in changes(&mut rng, grid, look) {
            a.mark(i);
            b.mark(i);
        }
        let (x, y) = (a.step(now), b.step(now));
        assert_eq!(x.is_some(), y.is_some(), "look {look} at {now}");
        assert_eq!(a.at_rest(), b.at_rest());
        let (Some(x), Some(y)) = (x, y) else { continue };
        let leave = !y.leave.is_empty();
        assert_eq!(x.leave, leave, "look {look}");
        assert!(
            !leave || y.tiles.is_empty(),
            "those that leave the greys go alone"
        );
        let tiles = if leave { y.leave } else { y.tiles };
        assert_eq!(x.tiles, tiles, "look {look}");
        let turned = turned(&mut rng, &tiles);
        if turned.is_empty() {
            continue;
        }
        let most = a.most_rects(now);
        assert_eq!(most, b.most_rects(now));
        let (ra, rb) = (
            old::rects(&turned, most),
            rects(&turned, grid, most, Join::Runs),
        );
        let same = ra
            .iter()
            .map(|c| (c.col, c.row, c.cols, c.rows))
            .eq(rb.iter().map(tuple));
        assert!(same, "look {look}: {ra:?} / {rb:?}");
        if rng.one_in(25) {
            a.not_sent(&turned, now);
            b.not_sent(&turned, now);
        } else {
            a.flying(ra.len(), now);
            b.flying(rb.len(), now);
            sent += 1;
        }
    }
    assert!(sent > LOOKS / 10, "{sent} pictures went out");
}

#[test]
fn the_sender_is_inkblades() {
    use inkblade as old;
    let grid = Grid::new(old::COLS, old::ROWS);
    for gap in [old::SMOOTH_MS, old::STEADY_MS] {
        let pace = Pace {
            gap_ms: gap,
            big_percent: 30,
            settle_ms: None,
            max_in_flight: 36,
            flight_ms: 200,
            backoff_ms: 80,
            backoff_most_ms: 640,
            max_rects: 6,
            leave: Leave::Together,
        };
        let (mut a, mut b) = (old::Sender::new(gap), Sender::new(grid, pace));
        let mut rng = Rng(0x0bad_5eed_0000_0001 + gap);
        let (mut now, mut sent) = (0u64, 0usize);
        for look in 0..LOOKS / 2 {
            now = later(&mut rng, now);
            if rng.one_in(900) {
                a.redrawn();
                b.redrawn();
            }
            for i in changes(&mut rng, grid, look) {
                // A dot that turned and turned back is nothing to send.
                if rng.one_in(9) {
                    a.unmark(i);
                    b.unmark(i);
                } else {
                    a.mark(i);
                    b.mark(i);
                }
            }
            let (x, y) = (a.step(now), b.step(now));
            assert_eq!(x.is_some(), y.is_some(), "look {look} at {now}");
            assert_eq!(a.at_rest(), b.at_rest());
            let (Some(x), Some(y)) = (x, y) else { continue };
            assert_eq!((&x.tiles, &x.leave), (&y.tiles, &y.leave), "look {look}");
            let most = a.most_rects(now);
            assert_eq!(most, b.most_rects(now));
            let mut count = 0;
            let mut all = Vec::new();
            for part in [&y.leave, &y.tiles] {
                let turned = turned(&mut rng, part);
                if turned.is_empty() {
                    continue;
                }
                let (ra, rb) = (
                    old::rects(&turned, most),
                    rects(&turned, grid, most, Join::Pieces),
                );
                let same = ra
                    .iter()
                    .map(|c| (c.col, c.row, c.cols, c.rows))
                    .eq(rb.iter().map(tuple));
                assert!(same, "look {look}: {ra:?} / {rb:?}");
                count += ra.len();
                all.extend(turned);
            }
            if all.is_empty() {
                continue;
            }
            if rng.one_in(25) {
                a.not_sent(&all, now);
                b.not_sent(&all, now);
            } else {
                a.flying(count, now);
                b.flying(count, now);
                sent += 1;
            }
        }
        assert!(sent > LOOKS / 20, "{sent} pictures went out");
    }
}

#[test]
fn the_sender_is_inkboys() {
    use inkboy as old;
    let grid = Grid::new(old::COLS, old::ROWS);
    let pace = Pace {
        gap_ms: 120,
        big_percent: 35,
        settle_ms: Some(100),
        max_in_flight: 32,
        flight_ms: 300,
        backoff_ms: 80,
        backoff_most_ms: 640,
        max_rects: 6,
        leave: Leave::First,
    };
    let (mut a, mut b) = (old::Sender::default(), Sender::new(grid, pace));
    let mut rng = Rng(0x0dd_ba11_5eed_0003);
    let (mut now, mut sent) = (0u64, 0usize);
    for look in 0..LOOKS {
        now = later(&mut rng, now);
        if rng.one_in(900) {
            a.redrawn();
            b.redrawn();
        }
        // The picture is not looked at at every step.
        if !rng.one_in(3) {
            let changed = changes(&mut rng, grid, look);
            for &i in &changed {
                a.mark(i % grid.cols, i / grid.cols);
                b.mark(i);
            }
            a.looked(changed.len(), now);
            b.looked(changed.len());
        }
        let (x, y) = (a.step(now), b.step(now));
        assert_eq!(x.is_some(), y.is_some(), "look {look} at {now}");
        assert_eq!(a.at_rest(), b.at_rest());
        let (Some(x), Some(y)) = (x, y) else { continue };
        // As the program will: the step's tiles as rectangles, one when the panel was full.
        let leave = !y.leave.is_empty();
        assert!(!leave || y.tiles.is_empty());
        let tiles = if leave { &y.leave } else { &y.tiles };
        let most = if y.recovered { 1 } else { b.most_rects(now) };
        let cells = rects(tiles, grid, most, Join::Runs);
        b.flying(cells.len(), now);
        assert_eq!(x.leave, leave, "look {look}");
        let same = x
            .cells
            .iter()
            .map(|c| (c.col, c.row, c.cols, c.rows))
            .eq(cells.iter().map(tuple));
        assert!(same, "look {look}: {:?} / {cells:?}", x.cells);
        if rng.one_in(25) {
            a.not_sent(&x.cells, now);
            let all: Vec<usize> = cells.iter().flat_map(|c| c.tiles(grid)).collect();
            b.not_sent(&all, now);
        } else {
            sent += 1;
        }
    }
    assert!(sent > LOOKS / 10, "{sent} pictures went out");
}

#[test]
fn the_dots_are_inkfiends() {
    use inkfiend_dots as old;
    let view = View::scaled(old::W, old::H, 5, 2).with_phase(1);
    let mut rng = Rng(0xfeed_face_cafe_0002);
    let palette: Vec<u8> = (0..768).map(|_| rng.below(256) as u8).collect();
    let (mut a, mut b) = (
        old::Dots::default(),
        Surface::new(view, old::TILE, Pattern::bayer4(), old::HYSTERESIS as u8),
    );
    let mut frame = vec![0u8; old::W * old::H];
    let (mut ta, mut tb) = (Vec::new(), Vec::new());
    for look in 0..400 {
        if look % 97 == 0 {
            let light = old::Light::from_index(look / 97);
            a.set_greys(old::greys(&palette, light));
            b.set_greys(old::greys(&palette, light));
        }
        // A picture that shimmers a little everywhere, with things that pass.
        match rng.below(6) {
            0 => frame.iter_mut().for_each(|p| *p = rng.below(256) as u8),
            1 => {}
            _ => {
                for _ in 0..rng.below(40) {
                    let (x, y, v) = (rng.below(300), rng.below(190), rng.below(256) as u8);
                    for row in y..y + 1 + rng.below(10) {
                        frame[row * old::W + x..row * old::W + x + 1 + rng.below(20)].fill(v);
                    }
                }
            }
        }
        a.look(&frame, &mut ta);
        b.look(&frame, &mut tb);
        assert_eq!(ta, tb, "look {look}");
        if look % 50 == 49 {
            a.draw_all();
            b.draw_all();
        } else {
            // Not every tile goes out at every look.
            for &i in ta.iter().filter(|i| (**i + look) % 3 != 0) {
                assert_eq!(a.draw(i), b.draw(i), "look {look} tile {i}");
            }
        }
        assert!(a.dots == b.dots(), "look {look}");
        assert!((0..b.grid().len()).all(|i| a.pending(i) == b.pending(i)));
    }
}
