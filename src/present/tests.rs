//! The presenter's own tests.

use super::*;
use crate::pace::Leave;
use crate::panel::Recorder;
use crate::panel::{Mode, Profile, Rect};
use crate::Canvas;
use crate::Ink;

const AREA: Rect = Rect::new(20, 10, 160, 100);

fn pace() -> Pace {
    Pace {
        gap_ms: 120,
        max_in_flight: 32,
        flight_ms: 300,
        leave: Leave::Together,
        ..Pace::default()
    }
}

/// A white canvas the panel has, in black and white, and its presenter.
fn shown(opts: Options) -> (Canvas, Presenter, Recorder) {
    let mut c = Canvas::new(200, 120);
    c.set_tiles(AREA, 20);
    c.fill(Ink::White);
    c.take_damage(&mut Vec::new());
    let mut p = Presenter::new(AREA, 20, pace(), opts);
    p.redrawn_quick(&c.frame());
    (c, p, Recorder::default())
}

#[test]
fn a_picture_drawn_again_at_every_look_comes_to_rest_when_nothing_in_it_changes() {
    let (mut c, mut p, mut panel) = shown(Options {
        rest: Some(Rest::default()),
        ..Options::default()
    });
    let mut rested = None;
    for look in 0..200u64 {
        // Cleared and drawn again every time: every tile is drawn in, none changes
        // once the box stands.
        let x = 40 + 3 * look.min(20) as i32;
        c.fill(Ink::White);
        c.rect(Rect::new(x, 35, 30, 30), Ink::Black);
        let (flush, _) = p.flush_canvas(look * 16, &mut panel, &mut c);
        if matches!(flush, Flush::Rested { .. }) {
            rested.get_or_insert(look * 16);
        }
    }
    // The box stood from 320 ms on; its last tiles went out a little after.
    let at = rested.expect("it never came to rest");
    assert!((1320..1700).contains(&at), "{at}");
    assert_eq!(p.stats().rests, 1);
    assert!(panel.updates().any(|u| u.mode == Mode::Grey));
}

#[test]
fn a_grey_mode_that_drives_only_what_changes_is_not_sent_what_has_not() {
    let rest = |flash_wear| Options {
        rest: Some(Rest {
            flash_wear,
            ..Rest::default()
        }),
        ..Options::default()
    };
    let greys = |panel: &Recorder| {
        (panel.updates())
            .filter(|u| matches!(u.mode, Mode::Grey | Mode::Flash))
            .map(|u| u.mode)
            .collect::<Vec<_>>()
    };
    // A panel whose grey mode drives every dot: shown once more in greys, as ever.
    let (mut c, mut p, mut panel) = shown(rest(0));
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    p.flush_canvas(2000, &mut panel, &mut c);
    assert_eq!(greys(&panel), [Mode::Grey]);
    // One that drives only what changes: nothing would turn, so nothing is sent,
    // and the tile is not looked at again.
    let (mut c, mut p, mut panel) = shown(rest(0));
    panel.lazy_grey = true;
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    assert_eq!(p.flush_canvas(2000, &mut panel, &mut c).0, Flush::Idle);
    assert_eq!(p.flush_canvas(4000, &mut panel, &mut c).0, Flush::Idle);
    assert_eq!((greys(&panel), p.stats().spared), (vec![], 1));
    // What the program draws again in real greys for the clean-up does change: sent.
    let (mut c, mut p, mut panel) = shown(rest(0));
    panel.lazy_grey = true;
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    let stride = c.width();
    let flush = p.flush(
        2000,
        &mut panel,
        c.pixels_mut(),
        stride,
        |_, r, pass, px| {
            if pass == Pass::Clean {
                px[(r.y as usize + 5) * stride + r.x as usize + 5] = 0x80;
            }
        },
    );
    assert!(matches!(flush, Flush::Rested { flash: false, .. }));
    // A flash drives every dot whatever the grey mode does.
    let (mut c, mut p, mut panel) = shown(rest(1));
    panel.lazy_grey = true;
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    p.flush_canvas(2000, &mut panel, &mut c);
    assert_eq!(greys(&panel), [Mode::Flash]);
}

#[test]
fn what_stands_is_topped_up_where_the_panel_can() {
    let opts = Options {
        top_up: Some(TopUp::default()),
        ..Options::default()
    };
    let tops = |panel: &Recorder| {
        (panel.updates())
            .filter(|u| u.mode == Mode::TopUp)
            .map(|u| u.rect)
            .collect::<Vec<_>>()
    };
    // A panel without the mode is not sent it.
    let (mut c, mut p, mut panel) = shown(opts);
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    p.flush_canvas(500, &mut panel, &mut c);
    assert!(tops(&panel).is_empty() && p.foreseen(9) > 0);
    // One that has it: not while the dots are on their way, then once.
    let (mut c, mut p, mut panel) = shown(opts);
    panel.top_up = true;
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(1000, &mut panel, &mut c);
    let before = p.foreseen(9);
    p.flush_canvas(1100, &mut panel, &mut c);
    assert!(tops(&panel).is_empty());
    p.flush_canvas(1120, &mut panel, &mut c);
    assert_eq!(tops(&panel), [Rect::new(40, 30, 20, 20)]);
    // Less than half of it is kept (the weights' share, dot by dot).
    assert!((1..before / 2).contains(&p.foreseen(9)));
    p.flush_canvas(1400, &mut panel, &mut c);
    assert_eq!((tops(&panel).len(), p.stats().topped), (1, 1));
    // A tile that goes on changing is left alone until it stands.
    for k in 0..10 {
        c.rect(Rect::new(45 + k, 30, 1, 5), Ink::Black);
        p.flush_canvas(2000 + k as u64 * 120, &mut panel, &mut c);
    }
    assert_eq!(tops(&panel).len(), 1);
    p.flush_canvas(3200, &mut panel, &mut c);
    assert_eq!(tops(&panel).len(), 2);
    // A shadow too faint to be seen is not worth an update.
    c.rect(Rect::new(100, 50, 1, 1), Ink::Black);
    p.flush_canvas(4000, &mut panel, &mut c);
    p.flush_canvas(4200, &mut panel, &mut c);
    assert_eq!(tops(&panel).len(), 2);
}

#[test]
fn what_moves_goes_direct_while_the_panel_can_and_quick_when_it_cannot() {
    let mode = |panel: &Recorder| panel.calls.last().unwrap()[0].mode;
    let (mut c, mut p, mut panel) = shown(Options::default());
    // A panel without the mode: quick, as ever.
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    assert_eq!((mode(&panel), p.is_direct()), (Mode::Quick, false));
    // It has it now (it has warmed up): the next thing that moves goes direct...
    panel.direct = true;
    c.rect(Rect::new(45, 35, 10, 10), Ink::White);
    p.flush_canvas(1000, &mut panel, &mut c);
    assert_eq!((mode(&panel), p.is_direct()), (Mode::Direct, true));
    // ...and quick again when it is gone, with nothing done by the program.
    panel.direct = false;
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(2000, &mut panel, &mut c);
    assert_eq!((mode(&panel), p.is_direct()), (Mode::Quick, false));
    // Turned off, or with a picture of four greys, the panel is not taken up on it.
    panel.direct = true;
    for opts in [
        Options {
            direct: false,
            ..Options::default()
        },
        Options {
            quick: Mode::Quick4,
            ..Options::default()
        },
    ] {
        let (mut c, mut p, _) = shown(opts);
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        assert_eq!((mode(&panel), p.is_direct()), (opts.quick, false));
    }
}

#[test]
fn what_leaves_the_greys_goes_direct_where_the_panel_can() {
    let mut c = Canvas::new(200, 120);
    c.set_tiles(AREA, 20);
    c.fill(Ink::White);
    c.take_damage(&mut Vec::new());
    let mut p = Presenter::new(AREA, 20, pace(), Options::default());
    p.redrawn(&c.frame());
    let mut panel = Recorder {
        direct: true,
        ..Recorder::default()
    };
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    // One tile that leaves them and, beside it, one that has: one picture, one update.
    c.rect(Rect::new(45, 35, 30, 10), Ink::White);
    c.rect(Rect::new(47, 37, 20, 2), Ink::Black);
    p.flush_canvas(1000, &mut panel, &mut c);
    let direct = |x, w| {
        vec![Update {
            rect: Rect::new(x, 30, w, 20),
            mode: Mode::Direct,
        }]
    };
    assert_eq!(panel.calls, vec![direct(40, 20), direct(40, 40)]);
    // The panel has lost the mode: what leaves the greys does so in the mode for it.
    p.redrawn(&c.frame());
    panel.direct = false;
    c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
    p.flush_canvas(2000, &mut panel, &mut c);
    assert_eq!(panel.calls[2][0].mode, Mode::Mono);
    // Nor does it go direct with a picture of four greys, or when that is turned off.
    panel.direct = true;
    for (opts, mode) in [
        (
            Options {
                direct: false,
                ..Options::default()
            },
            Mode::Mono,
        ),
        (
            Options {
                quick: Mode::Quick4,
                ..Options::default()
            },
            Mode::Quick4,
        ),
    ] {
        let (mut c, mut p, _) = shown(opts);
        p.redrawn(&c.frame());
        c.rect(Rect::new(45, 35, 10, 10), Ink::Black);
        p.flush_canvas(0, &mut panel, &mut c);
        assert_eq!(panel.calls.last().unwrap()[0].mode, mode);
    }
}

/// On the simulated panel: a page at rest in real greys is turned, and is there in the
/// direct mode's time, no dot of it left behind.
#[test]
fn a_page_in_greys_turns_in_the_direct_modes_time() {
    use crate::panel::Profile;
    let there_ms = |direct: bool| {
        let mut c = Canvas::new(200, 120);
        c.set_tiles(AREA, 20);
        c.fill(Ink::Grey(0x88));
        c.take_damage(&mut Vec::new());
        let mut panel = crate::sim::SimPanel::new(200, 120, Profile::default());
        panel.set_direct(direct);
        let all = Update {
            rect: Rect::new(0, 0, 200, 120),
            mode: Mode::Grey,
        };
        panel.at(0).present(&c.frame(), &[all]).unwrap();
        let mut p = Presenter::new(AREA, 20, pace(), Options::default());
        p.redrawn(&c.frame());
        c.rect(AREA, Ink::Black);
        let done = p.flush_canvas(1000, panel.at(1000), &mut c).0;
        assert!(matches!(done, Flush::Sent { tiles: 40, .. }));
        assert_eq!(panel.wear().blind, 0);
        let at = AREA.y as usize * 200 + AREA.x as usize;
        assert!(panel.view(3000)[at] < 40);
        (0..).find(|t| !panel.busy(1000 + t)).unwrap()
    };
    assert_eq!((there_ms(true), there_ms(false)), (60, 180));
}

#[test]
fn what_was_drawn_goes_out_once_in_rectangles_of_whole_tiles() {
    let (mut c, mut p, mut panel) = shown(Options::default());
    assert_eq!(
        (p.grid(), p.area(), p.tile_rect(9)),
        (Grid::new(8, 5), AREA, Rect::new(40, 30, 20, 20))
    );
    c.rect(Rect::new(45, 35, 30, 10), Ink::Black);
    assert_eq!(
        p.flush_canvas(0, &mut panel, &mut c).0,
        Flush::Sent {
            tiles: 2,
            updates: 1
        }
    );
    assert_eq!(
        panel.calls,
        vec![vec![Update {
            rect: Rect::new(40, 30, 40, 20),
            mode: Mode::Quick
        }]]
    );
    assert_eq!(panel.screen, c.pixels());
    assert_eq!(p.flush_canvas(40, &mut panel, &mut c).0, Flush::Idle);
    let s = p.stats();
    assert_eq!(
        (s.presents, s.updates, s.tiles, s.dots, s.skipped),
        (1, 1, 2, 300, 0)
    );
}

#[test]
fn a_tile_that_is_as_the_panel_has_it_is_not_sent() {
    let (mut c, mut p, mut panel) = shown(Options::default());
    // Drawn and wiped again before it was sent: the tiles were damaged, nothing turned.
    c.rect(Rect::new(45, 35, 30, 10), Ink::Black);
    c.rect(Rect::new(45, 35, 30, 10), Ink::White);
    assert_eq!(p.flush_canvas(0, &mut panel, &mut c).0, Flush::Unchanged);
    assert!(panel.calls.is_empty());
    assert_eq!(p.stats().skipped, 2);
    // Asked to send whatever is due: they go.
    let (mut c, mut p, mut panel) = shown(Options {
        skip_unchanged: false,
        ..Options::default()
    });
    c.rect(Rect::new(45, 35, 30, 10), Ink::Black);
    c.rect(Rect::new(45, 35, 30, 10), Ink::White);
    assert_eq!(
        p.flush_canvas(0, &mut panel, &mut c).0,
        Flush::Sent {
            tiles: 2,
            updates: 1
        }
    );
}

#[test]
fn what_the_panel_refuses_is_sent_again_after_a_pause() {
    let (mut c, mut p, mut panel) = shown(Options {
        whole_after_full: true,
        ..Options::default()
    });
    c.rect(Rect::new(25, 15, 5, 5), Ink::Black);
    c.rect(Rect::new(165, 95, 5, 5), Ink::Black);
    panel.full = true;
    assert_eq!(p.flush_canvas(0, &mut panel, &mut c).0, Flush::Full);
    assert_eq!(
        p.flush_canvas(40, &mut panel, &mut c).0,
        Flush::Idle,
        "a pause first"
    );
    assert_eq!((panel.refused, p.stats().refused), (1, 1));
    panel.full = false;
    // All that waited as one rectangle, though the two tiles are far apart.
    assert_eq!(
        p.flush_canvas(120, &mut panel, &mut c).0,
        Flush::Sent {
            tiles: 2,
            updates: 1
        }
    );
    assert_eq!(panel.calls[0][0].rect, AREA);
    assert_eq!(panel.screen, c.pixels());
}

#[test]
fn tiles_shown_in_greys_leave_them_in_the_mode_that_drives_from_greys() {
    let (mut c, mut p, mut panel) = shown(Options::default());
    p.redrawn(&c.frame());
    c.dot(25, 15, Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    c.dot(26, 15, Ink::Black);
    c.dot(165, 95, Ink::Black);
    p.flush_canvas(200, &mut panel, &mut c);
    let modes: Vec<Vec<Mode>> = panel
        .calls
        .iter()
        .map(|c| c.iter().map(|u| u.mode).collect())
        .collect();
    assert_eq!(modes, vec![vec![Mode::Mono], vec![Mode::Mono, Mode::Quick]]);
    assert_eq!(
        panel.calls[1][0].rect,
        Rect::new(160, 90, 20, 20),
        "the one that leaves the greys first"
    );
}

#[test]
fn the_picture_at_rest_is_shown_once_more_in_greys() {
    let rest = Rest {
        still_ms: 500,
        flash_wear: 3,
        ..Rest::default()
    };
    let (mut c, mut p, mut panel) = shown(Options {
        rest: Some(rest),
        ..Options::default()
    });
    c.dot(25, 15, Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    assert_eq!(
        p.flush_canvas(400, &mut panel, &mut c).0,
        Flush::Idle,
        "not still long enough"
    );
    // The program may draw the tile in real greys for it.
    let stride = c.width();
    let mut asked = Vec::new();
    let done = p.flush(500, &mut panel, c.pixels_mut(), stride, |i, r, pass, px| {
        asked.push((i, r, pass));
        px[15 * stride + 27] = 0x88;
    });
    assert_eq!(
        done,
        Flush::Rested {
            tiles: 1,
            updates: 1,
            flash: false
        }
    );
    assert_eq!(asked, vec![(0, Rect::new(20, 10, 20, 20), Pass::Clean)]);
    assert_eq!(
        panel.calls[1],
        vec![Update {
            rect: Rect::new(20, 10, 20, 20),
            mode: Mode::Grey
        }]
    );
    assert_eq!(panel.screen[15 * 200 + 27], 0x88);
    assert_eq!(
        p.flush_canvas(2000, &mut panel, &mut c).0,
        Flush::Idle,
        "once"
    );
    // It is in greys now: its next change leaves them. Worn by three quick updates,
    // its clean-up is a flash.
    for k in 0..3 {
        c.dot(30 + k, 15, Ink::Black);
        p.flush_canvas(3000 + k as u64 * 200, &mut panel, &mut c);
    }
    assert_eq!(panel.calls[2][0].mode, Mode::Mono);
    assert_eq!(panel.calls[3][0].mode, Mode::Quick);
    assert_eq!(
        p.flush_canvas(5000, &mut panel, &mut c).0,
        Flush::Rested {
            tiles: 1,
            updates: 1,
            flash: true
        }
    );
    assert_eq!(panel.calls.last().unwrap()[0].mode, Mode::Flash);
    // A panel that is full then: again later, and nothing is lost.
    c.dot(40, 15, Ink::Black);
    p.flush_canvas(6000, &mut panel, &mut c);
    panel.full = true;
    assert_eq!(p.flush_canvas(7000, &mut panel, &mut c).0, Flush::Full);
    panel.full = false;
    assert_eq!(p.flush_canvas(7100, &mut panel, &mut c).0, Flush::Idle);
    assert!(matches!(
        p.flush_canvas(8000, &mut panel, &mut c).0,
        Flush::Rested { .. }
    ));
}

#[test]
fn dot_by_dot_no_dot_is_asked_to_turn_on_its_way() {
    use crate::{Profile, SimPanel};
    // A bar that slides a dot at every look, sixty looks a second, for a second.
    let run = |per_dot: Option<u64>| {
        let profile = Profile::default();
        let mut c = Canvas::new(200, 120);
        c.set_tiles(AREA, 20);
        c.fill(Ink::White);
        c.take_damage(&mut Vec::new());
        let mut p = Presenter::new(
            AREA,
            20,
            Pace::looks(&profile, 60),
            Options {
                per_dot,
                ..Options::default()
            },
        );
        p.redrawn_quick(&c.frame());
        let mut panel = SimPanel::new(200, 120, profile);
        for look in 0..60u64 {
            let now = look * 1000 / 60;
            c.fill(Ink::White);
            c.rect(Rect::new(30 + look as i32, 30, 12, 60), Ink::Black);
            p.flush_canvas(now, panel.at(now), &mut c);
        }
        // It stops: what is owed still goes, and the panel ends as the picture is.
        for look in 60..90u64 {
            let now = look * 1000 / 60;
            p.flush_canvas(now, panel.at(now), &mut c);
        }
        assert!(p.at_rest(), "nothing is left waiting");
        let wrong = panel
            .view(3000)
            .iter()
            .zip(c.pixels())
            .filter(|(a, b)| a.abs_diff(**b) > 70)
            .count();
        assert_eq!(wrong, 0, "the picture has arrived");
        (panel.wear(), p.stats())
    };
    let (tiles, _) = run(None);
    let (dots, stats) = run(Some(120));
    assert!(
        tiles.turned_round > 200,
        "tile by tile, dots are turned round: {}",
        tiles.turned_round
    );
    assert_eq!(dots.turned_round, 0);
    assert_eq!((dots.refused, stats.refused), (0, 0));
    assert!(dots.quick_turns <= tiles.quick_turns);
}

#[test]
fn a_rectangle_marks_the_tiles_it_touches() {
    let (mut c, mut p, mut panel) = shown(Options {
        skip_unchanged: false,
        ..Options::default()
    });
    p.mark_rect(Rect::new(0, 0, 45, 35));
    p.mark_rect(Rect::new(500, 500, 10, 10));
    let stride = c.width();
    let done = p.flush(0, &mut panel, c.pixels_mut(), stride, |_, _, _, _| {});
    assert_eq!(
        done,
        Flush::Sent {
            tiles: 4,
            updates: 1
        }
    );
    assert_eq!(panel.calls[0][0].rect, Rect::new(20, 10, 40, 40));
}

#[test]
fn a_panel_that_fails_is_told_apart_from_one_that_is_full() {
    let (mut c, mut p, mut panel) = shown(Options::default());
    c.rect(Rect::new(25, 15, 5, 5), Ink::Black);
    panel.failing = true;
    assert_eq!(p.flush_canvas(0, &mut panel, &mut c).0, Flush::Failed);
    let s = p.stats();
    assert_eq!((s.refused, s.failed, s.presents), (1, 1, 0));
    // What was due is owed all the same, and goes when the panel takes it again.
    panel.failing = false;
    let mut sent = false;
    for now in (40..2000).step_by(40) {
        if matches!(
            p.flush_canvas(now, &mut panel, &mut c).0,
            Flush::Sent { .. }
        ) {
            sent = true;
            break;
        }
    }
    assert!(sent, "the tile was owed");
    assert_eq!(panel.screen, c.pixels());
}

#[test]
fn the_default_way_is_the_default_panels() {
    let all = Options {
        rest: Some(Rest {
            foresee: Some(Foresee::default()),
            ..Rest::default()
        }),
        per_dot: Some(120),
        by_speed: Some(BySpeed {
            dot_ms: 120,
            turn_percent: 10,
        }),
        top_up: Some(TopUp::default()),
        ..Options::default()
    };
    assert_eq!(all.with_profile(&Profile::default()), all);
    assert_eq!(
        Options::default().with_profile(&Profile::default()),
        Options::default()
    );
}

#[test]
fn a_panels_own_times_go_into_the_way_of_presenting() {
    // eros at 25 degrees: quick 36 frames, direct 18, a top-up 12, greys 60, at 85 a second.
    let p = Profile::of_frames(85, 36, 60, 64)
        .with_direct_frames(85, 18)
        .with_top_up_frames(85, 12);
    let o = Options {
        rest: Some(Rest::default()),
        top_up: Some(TopUp::default()),
        per_dot: Some(1),
        ..Options::default()
    }
    .with_profile(&p);
    let top = o.top_up.unwrap();
    assert_eq!((top.turn_ms, top.takes_ms), (423, 141));
    assert_eq!((o.per_dot, o.direct_percent), (Some(423), 49));
    assert_eq!(o.rest.unwrap().grey_ms, 1410);
    // A direct mode that is no quicker than the quick one is taken at its word.
    let slow = Options::default().with_profile(&p.with_direct_ms(423));
    assert_eq!(slow.direct_percent, 100);
}

#[test]
fn another_pace_keeps_what_waits() {
    let (mut c, mut p, mut panel) = shown(Options::default());
    c.rect(Rect::new(25, 15, 5, 5), Ink::Black);
    p.flush_canvas(0, &mut panel, &mut c);
    c.rect(Rect::new(25, 15, 5, 5), Ink::White);
    assert_eq!(p.flush_canvas(40, &mut panel, &mut c).0, Flush::Idle);
    // The panel has cooled: a tile goes again only after 400 ms now.
    p.set_pace(Pace {
        gap_ms: 400,
        ..pace()
    });
    assert_eq!(p.flush_canvas(200, &mut panel, &mut c).0, Flush::Idle);
    assert!(matches!(
        p.flush_canvas(400, &mut panel, &mut c).0,
        Flush::Sent { .. }
    ));
}
