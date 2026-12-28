//! Region contours that cross themselves, and outline primitives that do. The Layer Format allows
//! neither (4.10.3, 4.5.1.6) and gives them no meaning, so every lobe is kept and a note says so.
//! Contours that only touch themselves come through without a word.
//!
//! Every file is original hand-written CC0 text. Each test works its area out in a comment, and
//! the reader must meet it within 0.001 mm².

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::f64::consts::PI;

use board_model::{Contour, CopperItem, Graphic, ReadOutcome, Segment, Severity};
use gerber::{read_set, SetFile};

/// Millimeters, two integer and four decimal digits: `10000` is 1 mm.
const HEAD: &str = "%FSLAX24Y24*%\n%MOMM*%\n";
const CROSSED: &str = "1 region contour(s) cross themselves, the first at";

fn at(x: f64, y: f64) -> String {
    format!("X{:.0}Y{:.0}", x * 1e4, y * 1e4)
}

/// One contour through these corners, in mm, and back to the first.
fn contour(corners: &[(f64, f64)]) -> String {
    corners
        .iter()
        .chain(corners.first())
        .enumerate()
        .map(|(i, &(x, y))| format!("{}D0{}*\n", at(x, y), if i == 0 { 2 } else { 1 }))
        .collect()
}

fn region(corners: &[(f64, f64)]) -> String {
    format!("G36*\nG01*\n{}G37*\n", contour(corners))
}

fn file(name: &str, attributes: &str, body: &str) -> SetFile {
    SetFile {
        name: name.into(),
        bytes: format!("{attributes}{HEAD}{body}M02*\n").into_bytes(),
    }
}

fn copper(body: &str) -> SetFile {
    file("top.gbr", "%TF.FileFunction,Copper,L1,Top*%\n", body)
}

/// The same drawing as copper, as the openings of a solder mask, and as silkscreen.
fn on_three_layers(body: &str) -> ReadOutcome {
    let files = [
        copper(body),
        file(
            "mask.gbr",
            "%TF.FileFunction,Soldermask,Top*%\n%TF.FilePolarity,Negative*%\n",
            body,
        ),
        file("silk.gbr", "%TF.FileFunction,Legend,Top*%\n", body),
    ];
    read_set("top.gbr", &files).unwrap()
}

/// The area inside a contour, arcs included exactly, whichever way it runs.
fn enclosed(c: &Contour) -> f64 {
    let twice: f64 = c
        .segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, to } => from.x * to.y - to.x * from.y,
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap().to_radians();
                let a = start_deg.to_radians();
                let e = a + sweep;
                radius * radius * sweep + radius * center.x * (e.sin() - a.sin())
                    - radius * center.y * (e.cos() - a.cos())
            }
        })
        .sum();
    (twice / 2.0).abs()
}

fn size(outer: &Contour, holes: &[Contour]) -> f64 {
    enclosed(outer) - holes.iter().map(enclosed).sum::<f64>()
}

/// What each layer covers: copper, mask openings, silkscreen.
fn areas(out: &ReadOutcome) -> [f64; 3] {
    let board = &out.board;
    [
        board
            .copper
            .iter()
            .map(|c| match c {
                CopperItem::Region { contour, holes, .. } => size(contour, holes),
                other => panic!("{other:?}"),
            })
            .sum(),
        board
            .mask_openings
            .iter()
            .map(|o| size(&o.contour, &o.holes))
            .sum(),
        board
            .graphics
            .iter()
            .map(|g| match g {
                Graphic::Area { contour, holes, .. } => size(contour, holes),
                other => panic!("{other:?}"),
            })
            .sum(),
    ]
}

fn warned(out: &ReadOutcome, words: &str) -> usize {
    out.notes
        .iter()
        .filter(|n| n.severity == Severity::Warning && n.message.contains(words))
        .count()
}

/// Draws `body` dark, and then clear on a dark 20 by 20 mm square, on all three layers.
fn check(what: &str, body: &str, area: f64, crosses: bool) {
    let square = region(&[(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)]);
    let clear = format!("{square}%LPC*%\n{body}");
    for (polarity, text, want) in [("dark", body, area), ("clear", &clear, 400.0 - area)] {
        let out = on_three_layers(text);
        for got in areas(&out) {
            assert!(
                (got - want).abs() <= 0.001,
                "{what}, {polarity}: got {got}, want {want}"
            );
        }
        let notes = if crosses { 3 } else { 0 };
        assert_eq!(
            warned(&out, CROSSED),
            notes,
            "{what}, {polarity}: {:?}",
            out.notes
        );
        assert_eq!(warned(&out, "cross"), notes, "{what}: {:?}", out.notes);
    }
}

#[test]
fn equal_lobes_are_both_kept() {
    // The diagonals of a 4 mm square meet at (3, 3). Each lobe is a triangle 4 wide and 2 high:
    // 4 mm². One runs each way, so the contour adds up to nothing.
    let body = region(&[(1.0, 1.0), (5.0, 5.0), (5.0, 1.0), (1.0, 5.0)]);
    check("equal lobes", &body, 8.0, true);
    let out = on_three_layers(&body);
    assert_eq!(warned(&out, "the first at (3.000, 3.000) mm"), 3);
}

#[test]
fn unequal_lobes_are_both_kept_whichever_is_larger() {
    // y = x and y = 5 - 1.25x meet at x = 20/9. Left: 5 * (20/9) / 2 = 50/9; right:
    // 4 * (4 - 20/9) / 2 = 32/9. Together 82/9 mm². Then the same turned half around, with the
    // small lobe first from the left.
    let left = [(0.0, 0.0), (4.0, 4.0), (4.0, 0.0), (0.0, 5.0)];
    let right = left.map(|(x, y)| (4.0 - x, 5.0 - y));
    for (what, corners) in [("large left", left), ("large right", right)] {
        let mut corners = corners.map(|(x, y)| (x + 1.0, y + 1.0));
        check(what, &region(&corners), 82.0 / 9.0, true);
        // The direction of a contour means nothing (4.10.3).
        corners.reverse();
        check(what, &region(&corners), 82.0 / 9.0, true);
    }
}

#[test]
fn three_lobes_in_a_row_are_all_kept() {
    // Crossings at (1, 1) and (3, 1): a triangle of 2 * 1 / 2 = 1, a square on its corner with
    // diagonals of 2, so 2, and a triangle of 4 * 2 / 2 = 4: 7 mm². The middle one runs against
    // the others.
    let corners = [
        (0.0, 0.0),
        (2.0, 2.0),
        (5.0, -1.0),
        (5.0, 3.0),
        (2.0, 0.0),
        (0.0, 2.0),
    ];
    let body = region(&corners.map(|(x, y)| (x + 2.0, y + 2.0)));
    check("three lobes", &body, 7.0, true);
}

#[test]
fn a_lobe_inside_a_lobe_stays_filled() {
    // A 10 mm square without its upper left 5 by 4 mm: 80 mm². The contour goes on into it and
    // around x 5..7, y 3..6 once more, crossing itself at (5, 6).
    let body = region(&[
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (5.0, 10.0),
        (5.0, 3.0),
        (7.0, 3.0),
        (7.0, 6.0),
        (0.0, 6.0),
    ]);
    check("a lobe inside a lobe", &body, 80.0, true);
    let out = on_three_layers(&body);
    assert_eq!(warned(&out, "the first at (5.000, 6.000) mm"), 3);
}

/// A 10 mm square with a 2 mm square at (4..6, 4..6) joined to its left side by a cut-in.
fn cut_in(clockwise: bool) -> String {
    let mut inner = [(4.0, 6.0), (6.0, 6.0), (6.0, 4.0), (4.0, 4.0)];
    if !clockwise {
        inner.reverse();
    }
    let mut corners = vec![
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (0.0, 10.0),
        (0.0, 5.0),
        (4.0, 5.0),
    ];
    corners.extend(inner);
    corners.extend([(4.0, 5.0), (0.0, 5.0)]);
    region(&corners)
}

#[test]
fn a_cut_in_stays_a_hole_whichever_way_it_runs() {
    // 100 - 4 = 96 mm², as the format draws it (4.10.4.7), without a note.
    check("a cut-in", &cut_in(true), 96.0, false);
    // Around the inner square the same way, the contour still only touches itself along the
    // cut-in, so it is read as any touching contour is: the inner square stays open.
    check("a cut-in run the wrong way", &cut_in(false), 96.0, false);
}

#[test]
fn lobes_between_arcs_that_cross_are_both_kept() {
    // Two upper half circles of radius 0.5 about (0.5, 0) and (1, 0), one run from its left end
    // to its right end and the other back, joined along y = 0. They cross at (0.75, 0.433). Each
    // lobe is a half disc less half of what the discs share:
    // PI r² / 2 - (2 PI / 3 - sqrt(3) / 2) r² / 2 each.
    let r2 = 0.25;
    let shared = (2.0 * PI / 3.0 - 3f64.sqrt() / 2.0) * r2;
    let body = "G36*\nG75*\nX10000Y10000D02*\nG02*\nX20000Y10000I5000J0D01*\nG01*\n\
                X25000Y10000D01*\nG03*\nX15000Y10000I-5000J0D01*\nG01*\nX10000Y10000D01*\nG37*\n";
    check("arcs that cross", body, PI * r2 - shared, true);
}

#[test]
fn contours_that_only_touch_themselves_need_no_note() {
    // Two 2 mm squares that share the corner (2, 2): 8 mm².
    let point = [
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 2.0),
        (4.0, 2.0),
        (4.0, 4.0),
        (2.0, 4.0),
        (2.0, 2.0),
        (0.0, 2.0),
    ];
    check("a shared corner", &region(&point), 8.0, false);
    // Arms of 2 by 6 and 2 by 5 mm that touch along x = 2 from y = 2 up: 22 mm².
    let edge = [
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 5.0),
        (2.0, 5.0),
        (2.0, 2.0),
        (2.0, 6.0),
        (0.0, 6.0),
    ];
    check("a shared edge", &region(&edge), 22.0, false);
}

#[test]
fn contours_of_one_statement_stay_separate() {
    // Two 1 mm squares, one run each way, and a figure eight of 8 mm²: 10 mm², one contour that
    // crosses itself.
    let body = format!(
        "G36*\nG01*\n{}{}{}G37*\n",
        contour(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
        contour(&[(2.0, 0.0), (2.0, 1.0), (3.0, 1.0), (3.0, 0.0)]),
        contour(&[(5.0, 5.0), (9.0, 9.0), (9.0, 5.0), (5.0, 9.0)]),
    );
    check("three contours", &body, 10.0, true);
}

#[test]
fn crossing_contours_are_counted_and_the_first_is_named() {
    let eight = |x: f64| region(&[(x, 1.0), (x + 2.0, 3.0), (x + 2.0, 1.0), (x, 3.0)]);
    let out = read_set("top.gbr", &[copper(&(eight(1.0) + &eight(5.0)))]).unwrap();
    assert_eq!(
        warned(
            &out,
            "2 region contour(s) cross themselves, the first at (2.000, 2.000) mm, which"
        ),
        1,
        "{:?}",
        out.notes
    );
    // In a block aperture the place is one in the block. Two flashes of 2 mm² draw 4 mm².
    let block = format!(
        "%ABD12*%\n{}%AB*%\nD12*\n{}D03*\n{}D03*\n",
        eight(1.0),
        at(10.0, 0.0),
        at(20.0, 0.0)
    );
    let out = read_set("top.gbr", &[copper(&block)]).unwrap();
    assert!((areas(&out)[0] - 4.0).abs() <= 0.001, "{:?}", areas(&out));
    assert_eq!(
        warned(
            &out,
            "at (2.000, 2.000) mm from the origin of its block aperture"
        ),
        1,
        "{:?}",
        out.notes
    );
}

#[test]
fn a_macro_outline_keeps_both_lobes() {
    // The figure eight of 8 mm² as an outline primitive, flashed dark, and clear on a 20 mm square.
    let square = region(&[(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)]);
    let define = "%AMEIGHT*4,1,4,0,0,4,4,4,0,0,4,0,0,0*%\n%ADD10EIGHT*%\n";
    let flash = format!("D10*\n{}D03*\n", at(5.0, 5.0));
    for (body, want) in [
        (format!("{define}{flash}"), 8.0),
        (format!("{define}{square}%LPC*%\n{flash}"), 392.0),
    ] {
        let out = read_set("top.gbr", &[copper(&body)]).unwrap();
        let got = areas(&out)[0];
        assert!((got - want).abs() <= 0.001, "got {got}, want {want}");
        assert_eq!(
            warned(
                &out,
                "1 outline(s) of macro apertures (primitive 4) cross themselves, the first in \
                 aperture D10,"
            ),
            1,
            "{:?}",
            out.notes
        );
    }
    // One that does not cross itself is a square of 16 mm², without a note.
    let plain = define.replace("4,4,4,0,0,4", "4,0,4,4,0,4");
    let out = read_set("top.gbr", &[copper(&format!("{plain}{flash}"))]).unwrap();
    assert!((areas(&out)[0] - 16.0).abs() <= 0.001);
    assert_eq!(warned(&out, "cross"), 0, "{:?}", out.notes);
}

#[test]
fn a_profile_that_crosses_itself_is_named() {
    let edge = |corners: &[(f64, f64)]| {
        let files = [
            copper(&region(&[(1.0, 1.0), (2.0, 1.0), (2.0, 2.0)])),
            file(
                "edge.gbr",
                "%TF.FileFunction,Profile,NP*%\n",
                &region(corners),
            ),
        ];
        read_set("top.gbr", &files).unwrap()
    };
    let out = edge(&[(0.0, 0.0), (4.0, 4.0), (4.0, 0.0), (0.0, 5.0)]);
    assert_eq!(warned(&out, "edge.gbr: 1 region contour(s) cross"), 1);
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    // Equal lobes bound no board, and both the crossing and the loss are told.
    let out = edge(&[(0.0, 0.0), (4.0, 4.0), (4.0, 0.0), (0.0, 4.0)]);
    assert_eq!(warned(&out, "edge.gbr: 1 region contour(s) cross"), 1);
    assert!(out.board.outline.outer.segments.is_empty());
    assert!(out
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("into equal parts")));
}
