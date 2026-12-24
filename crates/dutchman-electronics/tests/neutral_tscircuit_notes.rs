//! Altium boards written as Circuit JSON and read back: vias with their tenting, pads with their
//! mask margins, rounded and slotted plated pads, and bare holes, against the numbers in the
//! boards' README.txt within 0.001 mm. Nothing that came back whole has a loss note.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "altium", feature = "tscircuit"))]
use board_model::{Board, Contour, CopperItem, Hole, InputFormat, PadShape, Point, Segment};
use dutchman_board_core::Budget;
use std::path::Path;

/// One board as it came back from Circuit JSON, and the paths of the writer's notes.
struct Trip {
    back: Board,
    noted: Vec<String>,
}

fn trip(name: &str) -> Trip {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let read = altium_pcbdoc::Altium
        .read(&std::fs::read(boards.join(name)).unwrap())
        .unwrap();
    let mut doc = board_neutral::convert_read(&read).unwrap();
    // Only the writer's own notes are of interest here.
    doc.notes.clear();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    Trip {
        back: tscircuit_json::CircuitJson
            .read(&written.bytes)
            .unwrap()
            .board,
        noted: written
            .notes
            .into_iter()
            .flat_map(|n| n.field_paths)
            .collect(),
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn close(p: Point, x: f64, y: f64) -> bool {
    near(p.x, x) && near(p.y, y)
}

/// A plain pad as it came back.
#[derive(Debug)]
struct Pad {
    shape: PadShape,
    size: (f64, f64),
    turn: f64,
    hole: Option<Hole>,
    tented: [Option<bool>; 2],
    margin: [Option<f64>; 2],
}

impl Trip {
    fn pad(&self, x: f64, y: f64) -> Pad {
        let mut found = self.back.copper.iter().filter_map(|c| match c {
            CopperItem::Pad {
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                tented,
                mask_expansion,
                ..
            } if close(*at, x, y) => Some(Pad {
                shape: *shape,
                size: (*size_x, *size_y),
                turn: *rotation_deg,
                hole: *hole,
                tented: *tented,
                margin: *mask_expansion,
            }),
            _ => None,
        });
        let pad = found.next().unwrap_or_else(|| panic!("no pad at {x}, {y}"));
        assert!(found.next().is_none(), "two pads at {x}, {y}");
        pad
    }

    /// The ends of the noted paths that hold `part`, from there on, in order.
    fn ends(&self, part: &str) -> Vec<&str> {
        let mut ends: Vec<_> = self
            .noted
            .iter()
            .filter_map(|p| p.find(part).map(|i| &p[i + part.len()..]))
            .collect();
        ends.sort_unstable();
        ends
    }
}

#[test]
fn vias_come_back_with_their_tenting() {
    let trip = trip("vias-tenting.PcbDoc");
    let mut vias: Vec<_> = trip
        .back
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                drill,
                tented,
                ..
            } => Some((*at, *diameter, *drill, *tented)),
            _ => None,
        })
        .collect();
    vias.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let wanted = [
        (8.0, [false, false]),
        (16.0, [true, false]),
        (24.0, [false, true]),
        (32.0, [true, true]),
        (40.0, [false, false]),
    ];
    assert_eq!(vias.len(), wanted.len());
    for ((at, diameter, drill, tented), (x, sides)) in vias.into_iter().zip(wanted) {
        assert!(close(at, x, 15.0), "{at:?}");
        assert!(near(diameter, 0.6) && near(drill, 0.3), "{x}");
        assert_eq!(tented, sides.map(Some), "{x}");
    }
    // The format has no margin for a via. That is all these five lose.
    let lost = trip.ends("/vias/");
    assert!(!lost.is_empty());
    for end in lost {
        assert!(end.ends_with("/padstack/margins"), "{end}");
    }
}

#[test]
fn surface_pads_come_back_with_their_mask_margins() {
    // README.txt, "Pad mask overrides": rectangles of 2.000 by 1.000 at y 15.000.
    let trip = trip("pad-mask-overrides.PcbDoc");
    for (x, margin) in [
        (13.0, Some(0.1)),
        (17.0, Some(0.0)),
        (21.0, Some(0.2)),
        (25.0, None),
        (37.0, Some(0.1)),
    ] {
        let pad = trip.pad(x, 15.0);
        assert_eq!(pad.shape, PadShape::Rectangle, "{x}");
        assert!(near(pad.size.0, 2.0) && near(pad.size.1, 1.0), "{x}");
        assert!(pad.hole.is_none(), "{x}");
        match margin {
            Some(m) => {
                assert_eq!(pad.tented[0], Some(false), "{x}");
                assert!(
                    pad.margin[0].is_some_and(|got| near(got, m)),
                    "{x}: {pad:?}"
                );
            }
            // P4 is tented.
            None => assert_eq!(pad.tented[0], Some(true), "{x}"),
        }
    }
}

#[test]
fn plated_pads_come_back_with_one_mask_margin() {
    let trip = trip("pad-mask-overrides.PcbDoc");
    // P8 is 2.000 across and opens 0.1 past the edge of its 1.000 hole: 0.4 inside its own edge.
    let pad = trip.pad(41.0, 15.0);
    assert!(near(pad.size.0, 2.0), "{pad:?}");
    for side in pad.margin {
        assert!(side.is_some_and(|m| near(m, -0.4)), "{pad:?}");
    }
    // P5 has two margins, and P6 is tented on one side. One field cannot say either.
    for x in [29.0, 33.0] {
        let pad = trip.pad(x, 15.0);
        assert!(near(pad.size.0, 2.0), "{pad:?}");
        assert!(
            matches!(pad.hole, Some(Hole::Round { diameter }) if near(diameter, 1.0)),
            "{pad:?}"
        );
    }
    // Tented P4 loses the 0.1 under its mask, P5 its two margins, and P6 its tenting and margin.
    let count = |end: &str| {
        let ends = trip.ends("/pads/");
        ends.iter().filter(|e| e.ends_with(end)).count()
    };
    assert_eq!(count("/padstack/margins"), 3);
    assert_eq!(count("/padstack/tenting"), 1);
    assert_eq!(trip.ends("/pads/").len(), 4, "{:?}", trip.ends("/pads/"));
}

#[test]
fn a_round_pad_comes_back_with_its_turned_slot() {
    // Pad 3 of pad-hole-shapes has its slot turned 45 degrees. RND of all-features is turned 30
    // degrees, and its slot 15 more.
    for (board, x, y, size, width, length) in [
        ("pad-hole-shapes.PcbDoc", 25.0, 15.0, 3.0, 0.8, 2.2),
        ("all-features.PcbDoc", 34.1, 6.7, 1.8, 0.6, 1.4),
    ] {
        let pad = trip(board).pad(x, y);
        assert!(near(pad.size.0, size) && near(pad.size.1, size), "{pad:?}");
        let Some(Hole::Slot {
            width: w,
            length: l,
            rotation_deg,
        }) = pad.hole
        else {
            panic!("{board}: {pad:?}")
        };
        assert!(near(w, width) && near(l, length), "{board}: {pad:?}");
        let turn = (pad.turn + rotation_deg).rem_euclid(180.0);
        assert!(near(turn, 45.0), "{board}: {turn}");
    }
}

#[test]
fn a_rounded_plated_pad_comes_back_with_its_corners() {
    // Pad 6 of pad-shapes: 1.600 square, corners of radius 0.240, and a round hole of 0.800.
    let trip = trip("pad-shapes.PcbDoc");
    let pad = trip.pad(20.0, 24.0);
    assert!(near(pad.size.0, 1.6) && near(pad.size.1, 1.6), "{pad:?}");
    let PadShape::RoundedRectangle { radius_ratio } = pad.shape else {
        panic!("{pad:?}")
    };
    assert!(near(radius_ratio * 1.6, 0.24), "{radius_ratio}");
    assert!(
        matches!(pad.hole, Some(Hole::Round { diameter }) if near(diameter, 0.8)),
        "{pad:?}"
    );
}

#[test]
fn a_hole_as_wide_as_its_pad_comes_back_as_a_hole() {
    // The one pad of outline-with-hole is unplated: 3.000 across with a hole of 3.000, at (10, 15).
    let trip = trip("outline-with-hole.PcbDoc");
    assert!(trip.back.copper.is_empty(), "{:?}", trip.back.copper);
    // The board has a rectangular cut-out too.
    let cutouts = &trip.back.outline.cutouts;
    let round = |c: &&Contour| matches!(c.segments.first(), Some(Segment::Arc { .. }));
    let [cutout] = cutouts.iter().filter(round).collect::<Vec<_>>()[..] else {
        panic!("{cutouts:?}")
    };
    assert_eq!(cutouts.len(), 2);
    for segment in &cutout.segments {
        assert!(
            matches!(segment, Segment::Arc { center, radius, .. }
                if close(*center, 10.0, 15.0) && near(*radius, 1.5)),
            "{segment:?}"
        );
    }
    // The pad itself has no note; its number does, since a hole has none.
    let own = trip.ends("/pads/");
    assert!(own.iter().all(|end| end.contains('/')), "{own:?}");
    assert!(own.iter().any(|end| end.ends_with("/number")), "{own:?}");
}
