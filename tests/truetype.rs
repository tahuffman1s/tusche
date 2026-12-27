//! A TrueType font turned into dots.
#![cfg(feature = "truetype")]
// A list of ranges with one range in it is what is meant.
#![allow(clippy::single_range_in_vec_init)]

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
    // Smooth letters are the font's own shapes: where the letters cut to dots without
    // fitting have ink the smooth ones are dark, and the other way round.
    let plain = Face::from_ttf_unfitted(FONT, 24.0, &LATIN).unwrap();
    assert_eq!(
        plain.width("Smooth edges", 1),
        f.width_smooth("Smooth edges")
    );
    let mut crisp = Canvas::new(300, 50);
    crisp.fill(Ink::White);
    crisp.print(&plain, "Smooth edges", 8, 8, 1, Ink::Black);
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

/// How many of a stem's rows are not as wide as most of them: an "l" at each of several
/// sizes, as rows of ink.
fn ragged(f: &Face) -> usize {
    let mut c = Canvas::new(40, 60);
    c.fill(Ink::White);
    c.print(f, "l", 10, 4, 1, Ink::Black);
    let rows: Vec<usize> = (0..60)
        .map(|y| (0..40).filter(|x| c.pixels()[y * 40 + x] == 0).count())
        .filter(|n| *n > 0)
        .collect();
    let most = (1..=4)
        .max_by_key(|w| rows.iter().filter(|r| *r == w).count())
        .unwrap();
    // The ends of the stem may be cut or rounded; the rest must be alike.
    rows[1..rows.len() - 1]
        .iter()
        .filter(|r| **r != most)
        .count()
}

#[test]
fn fitted_letters_have_even_stems_and_keep_their_parts() {
    let mut uneven = (0, 0);
    for px in [11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 21.0] {
        let fitted = Face::from_ttf(FONT, px, &LATIN).unwrap();
        let plain = Face::from_ttf_unfitted(FONT, px, &LATIN).unwrap();
        assert_eq!(ragged(&fitted), 0, "a stem of uneven width at {px}");
        uneven.0 += ragged(&plain);
        // Every stem of a word as wide as every other.
        let widths = |f: &Face| {
            let mut c = Canvas::new(200, 40);
            c.fill(Ink::White);
            c.print(f, "llhkbdll", 4, 4, 1, Ink::Black);
            // A row through the stems, above the bowls and arches of the small letters.
            let y = 4 + f.ascent() as usize / 4 + 1;
            let row: Vec<bool> = (0..200).map(|x| c.pixels()[y * 200 + x] == 0).collect();
            let mut runs: Vec<usize> = row
                .split(|b| !*b)
                .map(|r| r.len())
                .filter(|n| *n > 0)
                .collect();
            runs.sort_unstable();
            runs.dedup();
            runs
        };
        assert_eq!(
            widths(&fitted).len(),
            1,
            "stems of {:?} dots at {px}",
            widths(&fitted)
        );
        uneven.1 += widths(&plain).len() - 1;
        // The dot of an i stays apart from its stem, at every size.
        let mut c = Canvas::new(20, 40);
        c.fill(Ink::White);
        c.print(&fitted, "i", 6, 4, 1, Ink::Black);
        let rows: Vec<bool> = (0..40)
            .map(|y| (0..20).any(|x| c.pixels()[y * 20 + x] == 0))
            .collect();
        let first = rows.iter().position(|r| *r).unwrap();
        let gap = rows[first..].iter().position(|r| !*r).unwrap() + first;
        assert!(
            rows[gap..].iter().any(|r| *r),
            "the dot of the i is gone at {px}"
        );
    }
    assert!(
        uneven.0 + uneven.1 > 0,
        "without fitting, stems are uneven at some size: {uneven:?}"
    );
}
