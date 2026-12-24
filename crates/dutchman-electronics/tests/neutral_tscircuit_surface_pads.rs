//! KiCad boards written as Circuit JSON and read back: surface pads whose copper has arcs, lies in
//! several contours, or has a gap. The numbers are those of the boards' README.txt. KiCad's page
//! point (X, Y) is (100 + X, -(100 + Y)) here.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "kicad", feature = "tscircuit"))]
use board_model::{CopperItem, InputFormat, Point, Segment};
use dutchman_board_core::{Budget, Note};
use std::path::Path;

/// The polygon pads without a hole that come back: part, number, and corners.
struct Back {
    pads: Vec<(String, String, Vec<Point>)>,
    notes: Vec<Note>,
}

fn trip(name: &str) -> Back {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/boards");
    let bytes = std::fs::read(boards.join(name)).unwrap();
    let read = kicad_pcb::KiCad.read(&bytes).unwrap();
    let mut doc = board_neutral::convert_read(&read).unwrap();
    // Only the writer's own notes are of interest here.
    doc.notes.clear();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let back = tscircuit_json::CircuitJson.read(&written.bytes).unwrap();
    let start = |s: &Segment| match s {
        Segment::Line { from, .. } => *from,
        Segment::Arc { .. } => panic!("an arc: {s:?}"),
    };
    let mut pads = Vec::new();
    for item in &back.board.copper {
        if let CopperItem::PolygonPad {
            number,
            shapes,
            hole: None,
            owner,
            ..
        } = item
        {
            let [only] = shapes.as_slice() else {
                panic!("{shapes:?}")
            };
            pads.push((
                owner.clone().unwrap_or_default(),
                number.clone().unwrap_or_default(),
                only.segments.iter().map(start).collect(),
            ));
        }
    }
    Back {
        pads,
        notes: written.notes,
    }
}

impl Back {
    fn pieces(&self, owner: &str, number: &str) -> Vec<&[Point]> {
        let own = self.pads.iter().filter(|p| p.0 == owner && p.1 == number);
        own.map(|p| p.2.as_slice()).collect()
    }

    /// How many paths that end in this have a note with this code.
    fn count(&self, code: &str, end: &str) -> usize {
        let notes = self.notes.iter().filter(|n| n.code == code);
        let paths = notes.flat_map(|n| &n.field_paths);
        paths.filter(|p| p.ends_with(end)).count()
    }

    /// How many whole pads have a note with this code.
    fn whole(&self, code: &str) -> usize {
        let notes = self.notes.iter().filter(|n| n.code == code);
        let last = |p: &&String| p.rsplit('/').nth(1) == Some("pads");
        notes.flat_map(|n| &n.field_paths).filter(last).count()
    }
}

fn area(points: &[Point]) -> f64 {
    let ends = points.iter().cycle().skip(1);
    let twice: f64 = points
        .iter()
        .zip(ends)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    (twice / 2.0).abs()
}

fn near(found: f64, expected: f64) {
    assert!((found - expected).abs() < 0.001, "{found} != {expected}");
}

fn holds(points: &[Point], x: f64, y: f64) -> bool {
    let ends = points.iter().cycle().skip(1);
    let crossed = points
        .iter()
        .zip(ends)
        .filter(|(a, b)| (a.y > y) != (b.y > y) && x < a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
    crossed.count() % 2 == 1
}

#[test]
fn chamfered_and_joined_pads_come_back_as_one_outline() {
    for board in ["pad-shapes.kicad_pcb", "k10-pad-shapes.kicad_pcb"] {
        let back = trip(board);
        // Pad 5 has cut and rounded corners.
        let [cut] = back.pieces("U1", "5")[..] else {
            panic!("{board}: pad 5")
        };
        near(area(cut), 5.6427);
        // Pad 6 is an anchor of 1 by 1 and an L, at (34, 15) on the page: six corners.
        let [joined] = back.pieces("U1", "6")[..] else {
            panic!("{board}: pad 6")
        };
        near(area(joined), 3.75);
        assert_eq!(back.whole("target.feature_dropped"), 0, "{board}");
    }
}

#[test]
fn arcs_pieces_and_a_ring_keep_their_copper() {
    use std::f64::consts::PI;
    let back = trip("pad-arcs.kicad_pcb");
    for part in ["U1", "U2"] {
        // Half a disk of radius 1.5, and the half of its anchor of 1 that is outside it.
        let [half] = back.pieces(part, "1")[..] else {
            panic!("{part}: pad 1")
        };
        near(area(half), PI * (1.125 + 0.125));
        // An anchor of 0.6 by 0.6, and three quarters of a ring 0.4 wide with round ends.
        let [anchor, arc] = back.pieces(part, "2")[..] else {
            panic!("{part}: pad 2")
        };
        near(area(anchor), 0.36);
        near(area(arc), PI * (0.72 + 0.04));
        // An anchor of 0.5, and a ring from 1.05 to 1.35 around it.
        let [anchor, ring] = back.pieces(part, "3")[..] else {
            panic!("{part}: pad 3")
        };
        near(area(anchor), PI * 0.0625);
        near(area(ring), PI * 0.72);
    }
    // The ring of U1 is around (118, -108): copper at 1.2 from there, and none at 0.8.
    let ring = back.pieces("U1", "3")[1];
    for (far, copper) in [(1.2, true), (0.8, false), (0.1, false), (1.4, false)] {
        assert_eq!(
            holds(ring, 118.0 + far * 0.6, -108.0 + far * 0.8),
            copper,
            "{far}"
        );
        assert_eq!(
            holds(ring, 118.0 - far * 0.8, -108.0 + far * 0.6),
            copper,
            "{far}"
        );
    }
    assert_eq!(back.whole("target.feature_dropped"), 0);
    // All thirteen pads have arcs. Four have an arc and three a ring beside their anchor.
    assert_eq!(back.whole("geometry.approximated"), 13);
    assert_eq!(back.count("target.intent_flattened", "/padstack/layers"), 7);
}

#[test]
fn a_thin_ring_is_not_filled() {
    // An anchor of 0.5 and a ring 0.2 wide of radius 1.2, around (110, -110).
    let back = trip("copper-rule-ring-w0.2-d0.kicad_pcb");
    let (_, number, _) = &back.pads[0];
    let pads: Vec<_> = back.pads.iter().filter(|p| p.1 == *number).collect();
    let [(_, _, anchor), (_, _, ring)] = pads.as_slice() else {
        panic!("{} pieces", pads.len())
    };
    near(area(anchor), std::f64::consts::PI * 0.0625);
    near(area(ring), std::f64::consts::PI * 0.48);
    assert!(holds(ring, 110.0 + 0.72, -110.0 + 0.96));
    assert!(!holds(ring, 110.0 + 0.48, -110.0 + 0.64));
}
