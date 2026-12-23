//! A TrueType font turned into dots.
#![cfg(feature = "truetype")]

use tusche::face::LATIN;
use tusche::{Canvas, Face, Ink, Rect};

/// Atkinson Hyperlegible (SIL Open Font License, `fixtures/LICENSE-Atkinson.txt`).
const FONT: &[u8] = include_bytes!("fixtures/AtkinsonHyperlegible-Regular.ttf");

fn blacks(c: &Canvas) -> usize {
    c.pixels().iter().filter(|p| **p == 0).count()
}

#[test]
fn letters_are_cut_to_black_and_white_at_the_size_asked_for() {
    let f = Face::from_ttf(FONT, 32.0, &LATIN).unwrap();
    assert!(f.len() > 180, "{} letters", f.len());
    assert!((28..=40).contains(&f.line_height()), "{}", f.line_height());
    assert!(f.has('é') && f.has('—') && !f.has('語'));
    let mut c = Canvas::new(400, 60);
    c.set_tiles(Rect::new(0, 0, 400, 60), 20);
    c.fill(Ink::White);
    let mut tiles = Vec::new();
    c.take_damage(&mut tiles);
    c.print(&f, "Tusche égal", 10, 8, 1, Ink::Black);
    assert!(
        c.pixels().iter().all(|p| *p == 0 || *p == 255),
        "no half-grey edges"
    );
    let ink = blacks(&c);
    assert!((800..3000).contains(&ink), "{ink} dots of ink");
    // As wide as it is said to be, and only the tiles it is in are damaged.
    let w = f.width("Tusche égal", 1);
    let right = (0..400)
        .rev()
        .find(|x| (0..60).any(|y| c.pixels()[y * 400 + x] == 0))
        .unwrap() as i32;
    assert!(
        (w - 6..=w + 2).contains(&(right - 10)),
        "said {w}, drawn to {right}"
    );
    c.take_damage(&mut tiles);
    assert!(
        tiles.iter().all(|i| i % 20 <= (right as usize) / 20),
        "{tiles:?}"
    );
    // The same again: nothing to send.
    c.print(&f, "Tusche égal", 10, 8, 1, Ink::Black);
    assert!(!c.is_damaged());

    // A capital stands on the line: no ink below the ascent; a "g" hangs under it.
    let dots_below = |s: &str| {
        let mut c = Canvas::new(60, 60);
        c.fill(Ink::White);
        c.print(&f, s, 4, 4, 1, Ink::Black);
        (4 + f.ascent() as usize..60)
            .flat_map(|y| (0..60).map(move |x| (x, y)))
            .filter(|(x, y)| c.pixels()[y * 60 + x] == 0)
            .count()
    };
    assert_eq!(dots_below("H"), 0);
    assert!(dots_below("g") > 10);
}

#[test]
fn a_bigger_size_and_a_lower_cut_have_more_ink() {
    let ink = |f: &Face| {
        let mut c = Canvas::new(300, 80);
        c.fill(Ink::White);
        c.print(f, "ink", 4, 4, 1, Ink::Black);
        blacks(&c)
    };
    let small = Face::from_ttf(FONT, 16.0, &['a'..='z']).unwrap();
    let big = Face::from_ttf(FONT, 48.0, &['a'..='z']).unwrap();
    let heavy = Face::from_ttf_cut(FONT, 16.0, &['a'..='z'], 40).unwrap();
    assert_eq!(small.len(), 26);
    assert!(ink(&big) > 5 * ink(&small));
    assert!(ink(&heavy) > ink(&small));
    assert!(Face::from_ttf(b"not a font", 16.0, &LATIN).is_err());
    assert!(Face::from_ttf(FONT, 0.0, &LATIN).is_err());
    assert!(
        Face::from_ttf(FONT, 16.0, &['語'..='語']).is_err(),
        "no letter of the font was asked for"
    );
}

#[test]
fn text_in_greys_has_smooth_edges_and_is_the_same_drawn_twice() {
    let f = Face::from_ttf(FONT, 24.0, &LATIN).unwrap();
    assert!(f.is_smooth());
    let mut c = Canvas::new(300, 50);
    c.set_tiles(Rect::new(0, 0, 300, 50), 25);
    c.fill(Ink::White);
    c.print_smooth(&f, "Smooth edges", 8, 8, 0, 255);
    let mut greys: Vec<u8> = c.pixels().to_vec();
    greys.sort_unstable();
    greys.dedup();
    assert!(greys.len() > 8, "{greys:?}");
    assert!(
        greys.iter().all(|g| g % 17 == 0),
        "the panel's sixteen greys: {greys:?}"
    );
    assert!(greys.contains(&0) && greys.contains(&255));
    // Where the crisp letters have ink the smooth ones are dark, and the other way round.
    let mut crisp = Canvas::new(300, 50);
    crisp.fill(Ink::White);
    crisp.print(&f, "Smooth edges", 8, 8, 1, Ink::Black);
    let apart = c
        .pixels()
        .iter()
        .zip(crisp.pixels())
        .filter(|(s, k)| (**s < 100) != (**k == 0))
        .count();
    let ink = crisp.pixels().iter().filter(|p| **p == 0).count();
    assert!(apart * 6 < ink, "{apart} of {ink} dots apart");
    // Again: nothing changes, nothing to send.
    let mut tiles = Vec::new();
    c.take_damage(&mut tiles);
    c.print_smooth(&f, "Smooth edges", 8, 8, 0, 255);
    assert!(!c.is_damaged());
    // White on black, and off the edges of the canvas.
    c.fill(Ink::Black);
    c.print_smooth(&f, "Smooth edges", -20, 30, 255, 0);
    assert!(c.pixels().contains(&255) && c.pixels().iter().all(|g| g % 17 == 0));
}
