//! The `embedded-graphics` crate drawing onto a Tusche canvas.
#![cfg(feature = "embedded-graphics")]

use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::pixelcolor::{BinaryColor, Gray8};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle, Rectangle, Triangle};
use embedded_graphics::text::Text;
use tusche::{Canvas, Ink, Rect};

fn canvas() -> (Canvas, Vec<usize>) {
    let mut c = Canvas::new(400, 200);
    c.set_tiles(Rect::new(0, 0, 400, 200), 40);
    c.fill(Ink::White);
    let mut tiles = Vec::new();
    c.take_damage(&mut tiles);
    (c, tiles)
}

#[test]
fn its_shapes_and_letters_are_drawn_and_their_damage_noted() {
    let (mut c, mut tiles) = canvas();
    Circle::new(Point::new(90, 50), 60)
        .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
        .draw(&mut c.mono())
        .unwrap();
    c.take_damage(&mut tiles);
    assert_eq!(tiles, vec![12, 13, 22, 23], "the tiles the circle is in");
    // Its own disc is the same dots, give or take the rim.
    let (mut own, _) = canvas();
    own.disc(119, 79, 30, Ink::Black);
    let differ = c
        .pixels()
        .iter()
        .zip(own.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert!(differ < 250, "{differ} dots differ");

    // The same again: nothing changed, nothing to send.
    Circle::new(Point::new(90, 50), 60)
        .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
        .draw(&mut c.mono())
        .unwrap();
    assert!(!c.is_damaged());

    Text::new(
        "Tusche",
        Point::new(250, 30),
        MonoTextStyle::new(&FONT_10X20, BinaryColor::On),
    )
    .draw(&mut c.mono())
    .unwrap();
    c.take_damage(&mut tiles);
    assert_eq!(tiles, vec![6, 7], "the tiles the word is in");
    Triangle::new(
        Point::new(-50, 150),
        Point::new(30, 150),
        Point::new(-10, 500),
    )
    .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 3))
    .draw(&mut c.mono())
    .unwrap();
    assert!(c.pixels().iter().all(|p| *p == 0 || *p == 255));
}

#[test]
fn greys_come_out_as_dots_or_as_they_are() {
    let (mut c, _) = canvas();
    let area = Rectangle::new(Point::new(40, 40), Size::new(80, 80));
    area.into_styled(PrimitiveStyle::with_fill(Gray8::new(128)))
        .draw(&mut c.dotted())
        .unwrap();
    assert!(c.pixels().iter().all(|p| *p == 0 || *p == 255));
    assert_eq!(c.pixels().iter().filter(|p| **p == 0).count(), 80 * 80 / 2);
    // Dot by dot, as a picture is drawn: the same dots, so no damage.
    let mut tiles = Vec::new();
    c.take_damage(&mut tiles);
    c.dotted()
        .draw_iter(area.points().map(|p| Pixel(p, Gray8::new(128))))
        .unwrap();
    assert!(!c.is_damaged());
    area.into_styled(PrimitiveStyle::with_fill(Gray8::new(128)))
        .draw(&mut c.greys())
        .unwrap();
    assert_eq!(c.pixels().iter().filter(|p| **p == 128).count(), 80 * 80);
    c.mono().clear(BinaryColor::Off).unwrap();
    assert!(c.pixels().iter().all(|p| *p == 255));
}
