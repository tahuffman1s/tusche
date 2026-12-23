use tusche::{tiles, Join, Mode, Pace, Pattern, Profile, Sender, Surface, View};
#[test]
fn sketch() {
    let frame = vec![0u8; 320 * 200];
    let now_ms = 0u64;
    let view = View::scaled(320, 200, 5, 2);
    let mut surface = Surface::new(view, 8, Pattern::bayer4(), 10);
    surface.set_greys(Surface::plain_greys());
    let mut sender = Sender::new(surface.grid(), Pace::of(&Profile::default()));
    let mut changed = Vec::new();
    surface.look(&frame, &mut changed);
    changed.iter().for_each(|&i| sender.mark(i));
    let mut n = 0;
    if let Some(out) = sender.step(now_ms) {
        for (part, mode) in [(&out.leave, Mode::Mono), (&out.tiles, Mode::Quick)] {
            let turned: Vec<usize> = part.iter().copied().filter(|&i| surface.draw(i)).collect();
            let rects = tiles::rects(
                &turned,
                surface.grid(),
                sender.most_rects(now_ms),
                Join::Runs,
            );
            let _ = mode;
            n += rects.len();
            sender.flying(rects.len(), now_ms);
        }
    }
    assert_eq!(n, 1);
}
