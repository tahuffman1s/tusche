//! The shadows foreseen against the shadows a simulated panel has, on inks unlike each
//! other; and what cleaning by them saves.

use tusche::ghost::{self, Weights};
use tusche::present::{Foresee, Options, Rest, TopUp};
use tusche::sim::Ink;
use tusche::{Canvas, Ink as Paint, Pace, Presenter, Profile, Rect, SimPanel};

const W: usize = 160;
const H: usize = 120;
const TILE: usize = 20;
const AREA: Rect = Rect::new(0, 0, W as u32, H as u32);

/// A game of `looks` pictures, 60 a second: a box that runs to and fro along the top, a
/// score below that changes now and then, and a wide part that never does.
fn play(ink: Ink, rest: Option<Rest>, looks: u64) -> (SimPanel, Presenter, Canvas) {
    let profile = Profile::default();
    let mut panel = SimPanel::new(W, H, profile).with_ink(ink);
    let mut c = Canvas::new(W, H);
    c.set_tiles(AREA, TILE as u32);
    c.fill(Paint::White);
    c.take_damage(&mut Vec::new());
    let mut p = Presenter::new(
        AREA,
        TILE as u32,
        Pace::looks(&profile, 60),
        Options {
            rest,
            ..Options::default()
        },
    );
    p.redrawn_quick(&c.frame());
    for k in 0..looks {
        let now = k * 16;
        let x = (k * 3 % 240) as i32;
        let x = if x > 120 { 240 - x } else { x };
        c.rect(Rect::new(0, 0, W as u32, 40), Paint::White);
        c.rect(Rect::new(x, 8, 24, 24), Paint::Black);
        if k % 45 == 0 {
            c.rect(Rect::new(0, 60, 60, 20), Paint::White);
            c.rect(Rect::new((k / 45 % 5) as i32 * 10, 62, 8, 16), Paint::Black);
        }
        p.flush_canvas(now, panel.at(now), &mut c);
    }
    // It stops: what is owed goes, and (with a rest) the clean-ups.
    for k in 0..200 {
        let now = looks * 16 + k * 16;
        p.flush_canvas(now, panel.at(now), &mut c);
    }
    (panel, p, c)
}

fn tiles() -> impl Iterator<Item = Rect> {
    (0..H / TILE).flat_map(|ty| {
        (0..W / TILE).map(move |tx| {
            Rect::new(
                (tx * TILE) as i32,
                (ty * TILE) as i32,
                TILE as u32,
                TILE as u32,
            )
        })
    })
}

/// What the panel has, and what was foreseen with `weights`, tile by tile, when the
/// game is stopped in the middle (nothing cleaned).
fn both(ink: Ink, weights: Weights) -> (Vec<u64>, Vec<u64>) {
    let rest = Rest {
        still_ms: 1_000_000,
        foresee: Some(Foresee {
            weights,
            ..Foresee::default()
        }),
        ..Rest::default()
    };
    let (panel, p, _) = play(ink, Some(rest), 400);
    let g = p.ghost().expect("something was sent");
    (
        tiles().map(|r| panel.shadows_in(r)).collect(),
        tiles().map(|r| g.on(r)).collect(),
    )
}

fn as_ink(w: Weights) -> Ink {
    Ink {
        shadow: w.turn,
        rushed: w.rushed,
        most: w.most,
        grey_keeps: w.grey_keeps,
        grey_cleans: true,
        top_up_keeps: 30,
    }
}

const INKS: [Ink; 4] = [
    Ink {
        shadow: 10,
        most: 60,
        rushed: 0,
        grey_keeps: 25,
        grey_cleans: true,
        top_up_keeps: 30,
    },
    Ink {
        shadow: 6,
        most: 18,
        rushed: 4,
        grey_keeps: 10,
        grey_cleans: true,
        top_up_keeps: 30,
    },
    Ink {
        shadow: 14,
        most: 126,
        rushed: 8,
        grey_keeps: 40,
        grey_cleans: true,
        top_up_keeps: 30,
    },
    Ink {
        shadow: 4,
        most: 36,
        rushed: 8,
        grey_keeps: 25,
        grey_cleans: true,
        top_up_keeps: 30,
    },
];

#[test]
fn what_is_foreseen_follows_what_the_panel_has() {
    for ink in INKS {
        // With the ink's own numbers: close, tile by tile.
        let own = Weights {
            turn: ink.shadow,
            rushed: ink.rushed,
            most: ink.most,
            grey_keeps: ink.grey_keeps,
            top_up_keeps: ink.top_up_keeps,
        };
        let (has, said) = both(ink, own);
        let (total, miss): (u64, u64) = (
            has.iter().sum(),
            has.iter().zip(&said).map(|(h, s)| h.abs_diff(*s)).sum(),
        );
        println!(
            "ink {ink:?}: on the panel {total}, foreseen {}, off by {miss}",
            said.iter().sum::<u64>()
        );
        assert!(total > 0 && miss * 4 <= total, "{ink:?}: {miss} of {total}");
        // A tile nothing happened on has none, and none is foreseen.
        assert_eq!((has[has.len() - 1], said[said.len() - 1]), (0, 0));
    }
}

#[test]
fn the_weights_are_found_from_what_a_panel_shows_and_carry_to_another_game() {
    for ink in INKS {
        let (has, _) = both(ink, Weights::default());
        let found = ghost::fit(&has, |w| both(ink, w).1);
        // Found on one game, tried on a longer one on the same ink.
        let rest = Rest {
            still_ms: 1_000_000,
            foresee: Some(Foresee {
                weights: found,
                ..Foresee::default()
            }),
            ..Rest::default()
        };
        let (panel, p, _) = play(ink, Some(rest), 900);
        let g = p.ghost().unwrap();
        let (has, said): (Vec<u64>, Vec<u64>) = (
            tiles().map(|r| panel.shadows_in(r)).collect(),
            tiles().map(|r| g.on(r)).collect(),
        );
        let (total, miss): (u64, u64) = (
            has.iter().sum(),
            has.iter().zip(&said).map(|(h, s)| h.abs_diff(*s)).sum(),
        );
        println!("ink {ink:?}: found {found:?}; on the longer game off by {miss} of {total}");
        assert!(miss * 4 <= total, "{ink:?}: {miss} of {total}");
        let _ = as_ink(found);
    }
}

#[test]
fn unmeasured_a_panel_is_cleaned_too_often_rather_than_too_seldom() {
    // The weights as they come foresee at least what a common ink leaves.
    let (has, said) = both(INKS[0], Weights::default());
    assert!(said.iter().sum::<u64>() >= has.iter().sum::<u64>());
    for (h, s) in has.iter().zip(&said) {
        assert!(s * 10 >= h * 9, "a tile with {h} was foreseen as {s}");
    }
}

#[test]
fn cleaning_by_what_is_foreseen_cleans_less_for_the_same_picture() {
    let ink = INKS[0];
    let count = Rest {
        still_ms: 500,
        ..Rest::default()
    };
    let foreseen = Rest {
        foresee: Some(Foresee::default()),
        ..count
    };
    let (a, pa, _) = play(ink, Some(count), 600);
    let (b, pb, _) = play(ink, Some(foreseen), 600);
    let (sa, sb) = (pa.stats(), pb.stats());
    println!(
        "by count: {} dots cleaned in greys, shadows left {}; foreseen: {} dots, shadows left {}, {} tiles spared",
        a.wear().grey_turns, a.shadows(), b.wear().grey_turns, b.shadows(), sb.spared
    );
    assert!(sa.rests > 0 && sb.rests > 0 && sb.spared > 0);
    assert!(b.wear().grey_turns <= a.wear().grey_turns);
    // What is left where nothing was cleaned is below the bound, tile by tile.
    for (i, r) in tiles().enumerate() {
        let left = b.shadows_in(r) * 100 / (TILE * TILE) as u64;
        assert!(
            left < 2 * Foresee::default().clean as u64,
            "tile {i}: {left}"
        );
    }
}

#[test]
fn a_tile_that_stands_is_cleaned_while_the_rest_moves() {
    let ink = INKS[0];
    let each = Rest {
        still_ms: 500,
        each_tile: true,
        foresee: Some(Foresee::default()),
        ..Rest::default()
    };
    let whole = Rest {
        each_tile: false,
        ..each
    };
    // Stopped in the middle of the game (no time to rest at the end).
    let run = |rest: Rest| {
        let profile = Profile::default();
        let mut panel = SimPanel::new(W, H, profile).with_ink(ink);
        let mut c = Canvas::new(W, H);
        c.set_tiles(AREA, TILE as u32);
        c.fill(Paint::White);
        c.take_damage(&mut Vec::new());
        let mut p = Presenter::new(
            AREA,
            TILE as u32,
            Pace::looks(&profile, 60),
            Options {
                rest: Some(rest),
                ..Options::default()
            },
        );
        p.redrawn_quick(&c.frame());
        for k in 0..400u64 {
            let now = k * 16;
            let x = (k * 3 % 120) as i32;
            c.rect(Rect::new(0, 0, W as u32, 40), Paint::White);
            c.rect(Rect::new(x, 8, 24, 24), Paint::Black);
            if k < 30 {
                // A score that is written once, stroke by stroke, and then stands.
                c.rect(Rect::new(0, 80, 2 * (k as u32 + 1), 20), Paint::Black);
            }
            p.flush_canvas(now, panel.at(now), &mut c);
        }
        (panel.shadows_in(Rect::new(0, 80, 60, 20)), p.stats().rests)
    };
    let (left_each, rests_each) = run(each);
    let (left_whole, rests_whole) = run(whole);
    println!("the score's shadows while the game runs: each tile by itself {left_each} ({rests_each} clean-ups), the whole picture {left_whole} ({rests_whole})");
    assert!(rests_whole == 0 && rests_each > 0);
    assert!(
        left_each * 2 < left_whole,
        "{left_each} against {left_whole}"
    );
}

#[test]
fn what_moves_is_topped_up_behind_it_where_the_panel_can() {
    // An ink that leaves much, and more of a dot turned round on its way.
    let ink = INKS[2];
    let weights = Weights {
        turn: ink.shadow,
        rushed: ink.rushed,
        most: ink.most,
        grey_keeps: ink.grey_keeps,
        top_up_keeps: ink.top_up_keeps,
    };
    // The game stopped in the middle, nothing cleaned: with a top-up and without.
    let run = |top_up: bool| {
        let profile = Profile::default();
        let mut panel = SimPanel::new(W, H, profile).with_ink(ink);
        if top_up {
            panel = panel.with_top_up();
        }
        let mut c = Canvas::new(W, H);
        c.set_tiles(AREA, TILE as u32);
        c.fill(Paint::White);
        c.take_damage(&mut Vec::new());
        let mut p = Presenter::new(
            AREA,
            TILE as u32,
            Pace::looks(&profile, 60),
            Options {
                top_up: Some(TopUp {
                    weights,
                    ..TopUp::default()
                }),
                ..Options::default()
            },
        );
        p.redrawn_quick(&c.frame());
        for k in 0..600u64 {
            let now = k * 16;
            let x = (k * 3 % 240) as i32;
            let x = if x > 120 { 240 - x } else { x };
            c.rect(Rect::new(0, 0, W as u32, 40), Paint::White);
            c.rect(Rect::new(x, 8, 24, 24), Paint::Black);
            p.flush_canvas(now, panel.at(now), &mut c);
        }
        let foreseen = p.ghost().map_or(0, |g| g.on(AREA));
        (panel.shadows_in(AREA), foreseen, panel.wear(), p.stats())
    };
    let (with, foreseen, wear, stats) = run(true);
    let (without, foreseen_without, wear_without, stats_without) = run(false);
    println!(
        "shadows behind what moves: {with} with a top-up ({} tiles, {} dots; {foreseen} foreseen), {without} without ({foreseen_without} foreseen)",
        stats.topped, wear.top_ups
    );
    // A panel without the mode is never sent it.
    assert_eq!((stats_without.topped, wear_without.top_ups), (0, 0));
    assert!(stats.topped > 0 && wear.top_ups > 0);
    assert!(with * 2 < without, "{with} against {without}");
    // And what is foreseen goes on following what the panel has.
    assert!(
        foreseen.abs_diff(with) * 10 <= with.max(1),
        "{foreseen} foreseen, {with} there"
    );
    // No dot was turned for it: the panel turned as many as without.
    assert_eq!(wear.quick_turns, wear_without.quick_turns);
    // And it went in the calls that were made anyway.
    assert_eq!(stats.presents, stats_without.presents);
}

/// A game on a panel with a direct mode and a top-up, stopped in the middle: the panel,
/// and what was foreseen on it.
fn topped(ink: Ink, weights: Weights, moving: bool) -> (SimPanel, Presenter) {
    let profile = Profile::default();
    let mut panel = SimPanel::new(W, H, profile)
        .with_ink(ink)
        .with_direct()
        .with_top_up();
    let mut c = Canvas::new(W, H);
    c.set_tiles(AREA, TILE as u32);
    c.fill(Paint::White);
    c.take_damage(&mut Vec::new());
    let mut p = Presenter::new(
        AREA,
        TILE as u32,
        Pace::looks(&profile, 60),
        Options {
            top_up: Some(TopUp {
                weights,
                moving,
                ..TopUp::default()
            }),
            ..Options::default()
        },
    );
    p.redrawn_quick(&c.frame());
    for k in 0..600u64 {
        let now = k * 16;
        let x = (k * 3 % 240) as i32;
        let x = if x > 120 { 240 - x } else { x };
        c.rect(Rect::new(0, 0, W as u32, 40), Paint::White);
        c.rect(Rect::new(x, 8, 24, 24), Paint::Dots(100));
        p.flush_canvas(now, panel.at(now), &mut c);
    }
    (panel, p)
}

#[test]
fn a_dot_is_topped_up_once_a_turn_and_owed_no_more_than_a_turn_and_a_top_up() {
    let ink = INKS[2];
    let weights = Weights {
        turn: ink.shadow,
        rushed: ink.rushed,
        most: ink.most,
        grey_keeps: ink.grey_keeps,
        top_up_keeps: ink.top_up_keeps,
    };
    let profile = Profile::default();
    let most = profile.direct_ms() + profile.top_up_ms();
    for moving in [false, true] {
        let (panel, p) = topped(ink, weights, moving);
        let foreseen = p.ghost().map_or(0, |g| g.on(AREA));
        let (there, wear) = (panel.shadows_in(AREA), panel.wear());
        println!(
            "moving {moving}: {} top-ups of {} turns, owed at most {} ms, {there} there, {foreseen} foreseen",
            wear.top_ups,
            wear.quick_turns,
            panel.owed_most()
        );
        // Never more top-ups than turns: one a turn at the most.
        assert!(wear.top_ups > 0 && wear.top_ups <= wear.quick_turns);
        assert!(panel.owed_most() <= most, "{}", panel.owed_most());
        assert!(
            foreseen.abs_diff(there) * 10 <= there.max(1),
            "{foreseen} foreseen, {there} there"
        );
    }
    // Topping up what still moves leaves less.
    let (standing, moving) = (topped(ink, weights, false).0, topped(ink, weights, true).0);
    assert!(moving.shadows_in(AREA) < standing.shadows_in(AREA));
}

#[test]
fn what_a_top_up_keeps_is_found_from_a_panel_that_was_topped_up() {
    let ink = Ink {
        top_up_keeps: 50,
        ..INKS[0]
    };
    let own = Weights {
        turn: ink.shadow,
        rushed: ink.rushed,
        most: ink.most,
        grey_keeps: ink.grey_keeps,
        top_up_keeps: ink.top_up_keeps,
    };
    // What the panel has, tile by tile; and what any weights say for the same game.
    let (panel, _) = topped(ink, own, true);
    let measured: Vec<u64> = tiles().map(|r| panel.shadows_in(r)).collect();
    let found = ghost::fit(&measured, |w| {
        let (_, p) = topped(ink, w, true);
        let g = p.ghost().unwrap();
        tiles().map(|r| g.on(r)).collect()
    });
    println!("found {found:?}");
    assert_eq!(found.top_up_keeps, 50);
}
