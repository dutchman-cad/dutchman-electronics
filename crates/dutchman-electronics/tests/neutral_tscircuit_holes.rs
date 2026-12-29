//! Altium and KiCad boards written as Circuit JSON and read back: drilled pads that no element
//! holds as they are keep their holes. The numbers are those of the boards' README.txt, within
//! 0.001 mm. KiCad's page point (X, Y) is (100 + X, -(100 + Y)) here.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "altium", feature = "kicad", feature = "tscircuit"))]
use board_model::{Board, Contour, CopperItem, Hole, InputFormat, PadShape, Point, Segment};
use dutchman_board_core::Budget;
use std::path::Path;

/// One board before and after Circuit JSON, and the paths of the writer's notes by their code.
struct Trip {
    source: Board,
    back: Board,
    lost: Vec<String>,
    approximated: Vec<String>,
}

fn trip(name: &str) -> Trip {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let read = if name.ends_with(".PcbDoc") {
        let bytes = std::fs::read(crates.join("altium-pcbdoc/tests/boards").join(name)).unwrap();
        altium_pcbdoc::Altium.read(&bytes).unwrap()
    } else {
        let bytes = std::fs::read(crates.join("kicad-pcb/tests/boards").join(name)).unwrap();
        kicad_pcb::KiCad.read(&bytes).unwrap()
    };
    let mut doc = board_neutral::convert_read(&read).unwrap();
    // Only the writer's own notes are of interest here.
    doc.notes.clear();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let paths = |code: &str| {
        let with = written.notes.iter().filter(|n| n.code == code);
        with.flat_map(|n| n.field_paths.clone()).collect()
    };
    Trip {
        lost: paths("target.feature_dropped"),
        approximated: paths("geometry.approximated"),
        back: tscircuit_json::CircuitJson
            .read(&written.bytes)
            .unwrap()
            .board,
        source: read.board,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn close(p: Point, (x, y): (f64, f64)) -> bool {
    near(p.x, x) && near(p.y, y)
}

/// A point of a KiCad board's README.txt.
fn page(x: f64, y: f64) -> (f64, f64) {
    (100.0 + x, -(100.0 + y))
}

fn place(c: &CopperItem) -> Option<Point> {
    match c {
        CopperItem::Pad { at, .. } | CopperItem::PolygonPad { at, .. } => Some(*at),
        _ => None,
    }
}

fn corners(contour: &Contour) -> Vec<Point> {
    let from = |s: &Segment| match s {
        Segment::Line { from, .. } => *from,
        Segment::Arc { .. } => panic!("an arc: {s:?}"),
    };
    contour.segments.iter().map(from).collect()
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

fn round(hole: Option<Hole>, wanted: f64) -> bool {
    matches!(hole, Some(Hole::Round { diameter }) if near(diameter, wanted))
}

fn slot(hole: Option<Hole>, length: f64, width: f64, turn: f64) -> bool {
    matches!(hole, Some(Hole::Slot { width: w, length: l, rotation_deg })
        if near(w, width) && near(l, length)
            && near((rotation_deg - turn + 90.0).rem_euclid(180.0), 90.0))
}

impl Trip {
    fn pads_at(&self, at: (f64, f64)) -> Vec<&CopperItem> {
        let pads = self.back.copper.iter();
        pads.filter(|c| place(c).is_some_and(|p| close(p, at)))
            .collect()
    }

    fn pad_at(&self, at: (f64, f64)) -> &CopperItem {
        let found = self.pads_at(at);
        let [only] = found.as_slice() else {
            panic!("{at:?}: {found:?}")
        };
        only
    }

    /// The shape, size, and hole of a plain pad.
    fn plain(&self, at: (f64, f64)) -> (PadShape, f64, f64, Option<Hole>) {
        let CopperItem::Pad {
            shape,
            size_x,
            size_y,
            hole,
            plated: true,
            ..
        } = self.pad_at(at)
        else {
            panic!("{:?}", self.pad_at(at))
        };
        (*shape, *size_x, *size_y, *hole)
    }

    /// The corners and the hole of a drawn pad.
    fn drawn(&self, at: (f64, f64)) -> (Vec<Point>, Option<Hole>) {
        let CopperItem::PolygonPad {
            shapes,
            hole,
            plated: true,
            ..
        } = self.pad_at(at)
        else {
            panic!("{:?}", self.pad_at(at))
        };
        let [only] = shapes.as_slice() else {
            panic!("{shapes:?}")
        };
        (corners(only), *hole)
    }

    /// What the loss notes say about the source pad at this place: an empty path for the whole pad,
    /// or the paths of the layers whose copper differs.
    fn lost_at(&self, at: (f64, f64)) -> Vec<&str> {
        let mut pads = self.source.copper.iter();
        let i = pads
            .position(|c| place(c).is_some_and(|p| close(p, at)))
            .unwrap();
        let end = format!("/pads/pad-{i}");
        let mut rest: Vec<_> = self
            .lost
            .iter()
            .filter_map(|p| p.split_once(end.as_str()))
            .map(|(_, rest)| rest)
            .filter(|rest| rest.is_empty() || rest.starts_with("/padstack/layers/"))
            .collect();
        rest.sort_unstable();
        rest
    }

    fn in_chords(&self) -> bool {
        self.approximated.iter().any(|p| p.contains("/pads/"))
    }
}

#[test]
fn an_oval_pad_keeps_its_round_hole() {
    for (board, at, width, height, hole) in [
        (
            "k10-one-thru-hole-pads.kicad_pcb",
            page(25.0, 15.0),
            2.0,
            1.4,
            0.8,
        ),
        (
            "one-thru-hole-pads.kicad_pcb",
            page(25.0, 15.0),
            2.0,
            1.4,
            0.8,
        ),
    ] {
        let trip = trip(board);
        let (shape, x, y, drill) = trip.plain(at);
        assert!(near(x, width) && near(y, height), "{board}: {x} by {y}");
        assert!(
            matches!(shape, PadShape::RoundedRectangle { radius_ratio } if near(radius_ratio, 0.5)),
            "{board}: {shape:?}"
        );
        assert!(round(drill, hole), "{board}: {drill:?}");
        assert!(trip.lost_at(at).is_empty(), "{at:?}");
    }
    // Pads 2 to 4 of J2: 2.2 by 1.7 with a hole of 1.
    let trip = trip("all-features.PcbDoc");
    let pads = trip.back.copper.iter().filter(|c| {
        matches!(c, CopperItem::Pad { size_x, size_y, hole, plated: true, .. }
            if near(*size_x, 2.2) && near(*size_y, 1.7) && round(*hole, 1.0))
    });
    assert_eq!(pads.count(), 3);
}

/// A shape as its width, height, and corner radius: two spellings of one outline are equal.
fn outline_of(shape: PadShape, x: f64, y: f64) -> [f64; 3] {
    let radius = match shape {
        PadShape::Round | PadShape::Oval => x.min(y) / 2.0,
        PadShape::Rectangle => 0.0,
        PadShape::RoundedRectangle { radius_ratio } => x.min(y) * radius_ratio,
    };
    [x, y, radius]
}

/// The same three numbers of a contour centered on `at`.
fn outline_in(contour: &Contour, at: (f64, f64)) -> [f64; 3] {
    let (mut x, mut y, mut radius) = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut reach = |p: Point, r: f64| {
        x = x.max((p.x - at.0).abs() + r);
        y = y.max((p.y - at.1).abs() + r);
    };
    for segment in &contour.segments {
        match segment {
            Segment::Line { from, to } => {
                reach(*from, 0.0);
                reach(*to, 0.0);
            }
            Segment::Arc {
                center, radius: r, ..
            } => {
                reach(*center, *r);
                radius = radius.max(*r);
            }
        }
    }
    [2.0 * x, 2.0 * y, radius]
}

fn same(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| near(*a, b))
}

impl Trip {
    /// The one pad at this place has this front, this back, and this copper on each of
    /// `inner_layers` inner layers, and no note says that any of it is lost.
    fn keeps(
        &self,
        at: (f64, f64),
        front: [f64; 3],
        back: [f64; 3],
        inner_layers: usize,
        within: [f64; 3],
    ) {
        let CopperItem::Pad {
            shape,
            size_x,
            size_y,
            bottom: Some((bottom, bottom_x, bottom_y)),
            inner,
            hole,
            plated: true,
            ..
        } = self.pad_at(at)
        else {
            panic!("{:?}", self.pad_at(at))
        };
        let got = outline_of(*shape, *size_x, *size_y);
        assert!(same(got, front), "{at:?} front: {got:?}");
        let got = outline_of(*bottom, *bottom_x, *bottom_y);
        assert!(same(got, back), "{at:?} back: {got:?}");
        assert!(round(*hole, 0.8), "{at:?}: {hole:?}");
        assert_eq!(inner.len(), inner_layers, "{at:?}: {inner:?}");
        for (layer, contours) in inner {
            let [only] = contours.as_slice() else {
                panic!("{at:?} layer {layer}: {contours:?}")
            };
            let got = outline_in(only, at);
            assert!(same(got, within), "{at:?} layer {layer}: {got:?}");
        }
        assert!(self.lost_at(at).is_empty(), "{:?}", self.lost_at(at));
    }
}

#[test]
fn copper_that_differs_between_layers_keeps_its_hole() {
    // Round 2 on top and 2.4 by 1.6 below, on a board of two layers.
    let stack = trip("pad-stack-tmb.PcbDoc");
    let below = [2.4, 1.6, 0.0];
    stack.keeps((25.0, 15.0), [2.0, 2.0, 1.0], below, 0, [0.0; 3]);

    let trip = trip("k10-padstack.kicad_pcb");
    let square = [2.0, 2.0, 0.0];
    let oval = [3.0, 1.6, 0.8];
    trip.keeps(page(20.0, 12.0), square, oval, 2, square);
    let circle = [1.8, 1.8, 0.9];
    let rounded = [2.4, 1.6, 0.4];
    trip.keeps(page(30.0, 12.0), circle, rounded, 2, circle);
    // Pad 1 is round 1.2 on the inner layers, inside its front of 2 and its back of 3 by 1.5.
    let round_2 = [2.0, 2.0, 1.0];
    let long = [3.0, 1.5, 0.0];
    trip.keeps(page(10.0, 12.0), round_2, long, 2, [1.2, 1.2, 0.6]);
    // U2 is on the bottom side: the rectangle is on top, and the inner layers keep the circle.
    trip.keeps(page(25.0, 22.0), long, round_2, 2, round_2);

    // Pad 4 has rounded corners on three layers and a trapezoid on the back, which no surface pad
    // over a hole can be: the back is named as lost. The copper layers are 3 to 6 of the document.
    let at = page(40.0, 12.0);
    let (points, hole) = trip.drawn(at);
    let got = area(&points);
    assert!(near(got, 3.0627), "{got}");
    assert!(round(hole, 0.8), "{hole:?}");
    assert_eq!(trip.lost_at(at), ["/padstack/layers/layer-6"]);
    assert!(trip.in_chords());
}

#[test]
fn a_drawn_pad_keeps_its_slot() {
    let trip = trip("k10-oval-drills.kicad_pcb");
    // Three rectangles of 3 by 2 that are set off from their slots of 1.6 by 0.8.
    for (at, turn, wanted) in [
        (
            page(34.0, 10.0),
            0.0,
            [(32.9, 9.0), (35.9, 9.0), (35.9, 11.0), (32.9, 11.0)],
        ),
        (
            page(10.0, 18.0),
            90.0,
            [(9.0, 16.1), (11.0, 16.1), (11.0, 19.1), (9.0, 19.1)],
        ),
        (
            page(22.5, 26.3301),
            150.0,
            [
                (22.9526, 27.7462),
                (20.3546, 26.2462),
                (21.3546, 24.5141),
                (23.9526, 26.0141),
            ],
        ),
    ] {
        let (points, hole) = trip.drawn(at);
        assert!(slot(hole, 1.6, 0.8, turn), "{at:?}: {hole:?}");
        assert_eq!(points.len(), 4, "{at:?}");
        for (x, y) in wanted {
            let corner = page(x, y);
            assert!(
                points.iter().any(|p| close(*p, corner)),
                "{at:?}: {corner:?} in {points:?}"
            );
        }
        assert!(trip.lost_at(at).is_empty(), "{at:?}");
    }

    // Pad OCT has eight corners around a slot of 1.4 by 0.6 that is turned 45 degrees.
    let trip = self::trip("all-features.PcbDoc");
    let octagon = trip.source.copper.iter().find_map(|c| match c {
        CopperItem::PolygonPad { at, shapes, .. } if c.pad_number() == Some("OCT") => {
            Some(((at.x, at.y), shapes))
        }
        _ => None,
    });
    let (at, shapes) = octagon.unwrap();
    let (points, hole) = trip.drawn(at);
    assert!(slot(hole, 1.4, 0.6, 45.0), "{hole:?}");
    let source = corners(&shapes[0]);
    assert_eq!(points.len(), 8);
    for p in &source {
        assert!(points.iter().any(|q| close(*q, (p.x, p.y))), "{p:?}");
    }
}

#[test]
fn contours_that_overlap_come_back_as_one() {
    // Pad 8: a disk of radius 0.8 and a triangle, 4.38796 together, with a hole of 0.8.
    for board in ["pad-shapes.kicad_pcb", "k10-pad-shapes.kicad_pcb"] {
        let trip = trip(board);
        let pads: Vec<_> = trip
            .back
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::PolygonPad { hole: Some(_), .. }))
            .collect();
        let [pad] = pads.as_slice() else {
            panic!("{board}: {pads:?}")
        };
        assert_eq!(pad.pad_number(), Some("8"));
        let at = place(pad).unwrap();
        let (points, hole) = trip.drawn((at.x, at.y));
        let got = area(&points);
        assert!(near(got, 4.38796), "{board}: {got}");
        assert!(round(hole, 0.8), "{board}: {hole:?}");
        assert!(trip.in_chords(), "{board}");
        assert!(trip.lost_at((at.x, at.y)).is_empty(), "{board}");
    }
}

#[test]
fn the_copper_around_the_hole_is_written_where_a_pad_has_a_gap() {
    let disk = |radius: f64| std::f64::consts::PI * radius * radius;
    for (board, wanted, layers) in [
        // A disk of radius 0.25 around the hole. The ring around it is apart from it.
        ("copper-rule-ring-w0.2-d0.3.kicad_pcb", disk(0.25), 2),
        ("copper-rule-ring-w0.3-d0.3.kicad_pcb", disk(0.25), 2),
        ("copper-rule-ring-w0.4-d0.3.kicad_pcb", disk(0.25), 2),
        // The hole is on the ring, so the ring is written with its gap filled.
        ("copper-rule-custom-offset-drill.kicad_pcb", disk(1.35), 2),
        // One circle beside its hole is written whole.
        ("copper-rule-circle-offset-drill.kicad_pcb", disk(1.35), 0),
    ] {
        let trip = trip(board);
        let [pad] = trip.back.copper.as_slice() else {
            panic!("{board}: {:?}", trip.back.copper)
        };
        let at = place(pad).unwrap();
        let (points, hole) = trip.drawn((at.x, at.y));
        let got = area(&points);
        assert!(near(got, wanted), "{board}: {got} != {wanted}");
        assert!(round(hole, 0.3), "{board}: {hole:?}");
        let lost = trip.lost_at((at.x, at.y));
        assert_eq!(lost.len(), layers, "{board}: {lost:?}");
        assert!(lost.iter().all(|p| p.starts_with("/padstack/layers/")));
    }
}

#[test]
fn an_unplated_slot_comes_back_as_a_cutout() {
    // Pad 5 of pad-hole-shapes: 3 by 1.6 around a slot of 2.2 by 0.8. The unplated pad of
    // k10-oval-drills is as large as its slot of 2.4 by 1.
    for (board, at, length, width, faces) in [
        ("pad-hole-shapes.PcbDoc", (42.0, 15.0), 2.2, 0.8, 2),
        ("k10-oval-drills.kicad_pcb", page(41.0, 10.0), 2.4, 1.0, 0),
    ] {
        let trip = trip(board);
        let [cutout] = trip.back.outline.cutouts.as_slice() else {
            panic!("{board}: {:?}", trip.back.outline.cutouts)
        };
        // Its two round ends.
        let ends: Vec<_> = cutout
            .segments
            .iter()
            .filter_map(|s| match s {
                Segment::Arc { center, radius, .. } => Some((*center, *radius)),
                Segment::Line { .. } => None,
            })
            .collect();
        for side in [-1.0, 1.0] {
            let end = (at.0 + side * (length - width) / 2.0, at.1);
            assert!(
                ends.iter()
                    .any(|(center, r)| close(*center, end) && near(*r, width / 2.0)),
                "{board}: {end:?} in {ends:?}"
            );
        }
        let around = trip.pads_at(at);
        assert_eq!(around.len(), faces, "{board}: {around:?}");
        for pad in around {
            assert!(
                matches!(pad, CopperItem::Pad { size_x, size_y, hole: None, .. }
                    if near(*size_x, 3.0) && near(*size_y, 1.6)),
                "{board}: {pad:?}"
            );
            assert_eq!(pad.pad_number(), Some("5"));
        }
    }
}

#[test]
fn a_square_hole_is_named_and_never_drilled_round() {
    // Pad 4 of pad-hole-shapes: a square hole of 1 in a square of 2, at (34, 15).
    let trip = trip("pad-hole-shapes.PcbDoc");
    assert!(trip.pads_at((34.0, 15.0)).is_empty());
    assert_eq!(trip.lost_at((34.0, 15.0)), [""]);
}
