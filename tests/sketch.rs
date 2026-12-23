//! The sketch in the README, so that it stays true.
use tusche::present::{Flush, Options, Presenter};
use tusche::{Canvas, Ink, Pace, Recorder, Rect};

#[test]
fn sketch() {
    let (mut panel, now_ms, x, y) = (Recorder::default(), 0, 100, 100);
    let area = Rect::new(0, 0, 800, 600);
    let mut canvas = Canvas::new(800, 600);
    canvas.set_tiles(area, 20);
    let mut show = Presenter::new(area, 20, Pace::default(), Options::default());

    canvas.fill(Ink::White);
    canvas.disc(x, y, 30, Ink::Black);
    let (done, stray) = show.flush_canvas(now_ms, &mut panel, &mut canvas);
    assert!(matches!(done, Flush::Sent { .. }) && stray.is_none());
    assert_eq!(panel.calls.len(), 1);
}
