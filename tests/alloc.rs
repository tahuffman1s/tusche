//! A flush asks for no memory once its buffers have grown to the picture.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use tusche::present::{BySpeed, Foresee, Options, Rest, TopUp};
use tusche::{Canvas, Frame, Ink, Mode, Pace, Panel, Presenter, Profile, Rect, Refused, Update};

struct Counting;

static ASKED: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ASKED.fetch_add(1, Relaxed);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ASKED.fetch_add(1, Relaxed);
        System.realloc(ptr, layout, size)
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// A panel that has every mode and keeps nothing.
struct Takes;

impl Panel for Takes {
    fn present(&mut self, _: &Frame, _: &[Update]) -> Result<(), Refused> {
        Ok(())
    }

    fn supports(&self, _: Mode) -> bool {
        true
    }
}

/// How often memory was asked for by the flushes of the second half of a game.
fn asked(opts: Options) -> u64 {
    let area = Rect::new(0, 0, 160, 120);
    let mut c = Canvas::new(160, 120);
    c.set_tiles(area, 20);
    c.fill(Ink::White);
    c.take_damage(&mut Vec::new());
    let mut p = Presenter::new(area, 20, Pace::looks(&Profile::default(), 60), opts);
    p.redrawn_quick(&c.frame());
    let mut asked = 0;
    for k in 0..1200u64 {
        let x = (k * 3 % 240) as i32;
        let x = if x > 120 { 240 - x } else { x };
        c.rect(Rect::new(0, 0, 160, 40), Ink::White);
        c.rect(Rect::new(x, 8, 24, 24), Ink::Dots(90));
        if k % 45 == 0 {
            c.rect(Rect::new(0, 60, 60, 20), Ink::White);
            c.rect(Rect::new((k / 45 % 5) as i32 * 10, 62, 8, 16), Ink::Black);
        }
        let before = ASKED.load(Relaxed);
        p.flush_canvas(k * 16, &mut Takes, &mut c);
        if k >= 600 {
            asked += ASKED.load(Relaxed) - before;
        }
    }
    let s = p.stats();
    assert!(s.presents > 600, "{s:?}");
    asked
}

// One test, so that nothing else asks for memory meanwhile.
#[test]
fn a_flush_asks_for_no_memory_once_it_has_run_a_while() {
    let rest = Some(Rest {
        still_ms: 300,
        each_tile: true,
        foresee: Some(Foresee::default()),
        ..Rest::default()
    });
    let top_up = Some(TopUp::default());
    let ways = [
        ("tile by tile", Options::default()),
        (
            "dot by dot",
            Options {
                per_dot: Some(120),
                ..Options::default()
            },
        ),
        (
            "by its speed, cleaned and topped up",
            Options {
                by_speed: Some(BySpeed {
                    dot_ms: 120,
                    turn_percent: 30,
                }),
                rest,
                top_up,
                ..Options::default()
            },
        ),
        (
            "tile by tile in pieces, cleaned and topped up",
            Options {
                join: tusche::Join::Pieces,
                rest,
                top_up,
                ..Options::default()
            },
        ),
    ];
    for (name, opts) in ways {
        assert_eq!(asked(opts), 0, "{name}");
    }
}
