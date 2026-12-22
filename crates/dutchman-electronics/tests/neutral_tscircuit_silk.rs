//! Silkscreen and solder paste of our own boards written as Circuit JSON, against the numbers in the
//! boards' README.txt within 0.001 mm. The silkscreen is read back with our reader, which leaves
//! out solder paste, so we check that in the elements. A drawing has a note that it is left out
//! exactly when it is not in the file.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "altium", feature = "kicad", feature = "tscircuit"))]
use board_model::{Board, Contour, Graphic, InputFormat, Point, ReadOutcome, Segment, Side};
use dutchman_board_core::Budget;
use serde_json::Value;
use std::path::Path;

/// One board as Circuit JSON, as it was read back, and the drawings noted as left out.
struct Trip {
    elements: Vec<Value>,
    back: Board,
    left_out: usize,
}

fn trip(read: &ReadOutcome) -> Trip {
    let doc = board_neutral::convert_read(read).unwrap();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    // A note at the drawing itself, not at one of its fields.
    let drawing = |p: &&String| {
        p.strip_prefix("/boards/board/graphics/graphic-")
            .is_some_and(|rest| !rest.contains('/'))
    };
    let dropped = written
        .notes
        .iter()
        .filter(|n| n.code == "target.feature_dropped");
    Trip {
        elements: serde_json::from_slice(&written.bytes).unwrap(),
        back: tscircuit_json::CircuitJson
            .read(&written.bytes)
            .unwrap()
            .board,
        left_out: dropped.flat_map(|n| &n.field_paths).filter(drawing).count(),
    }
}

fn altium(name: &str) -> Trip {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let bytes = std::fs::read(boards.join(name)).unwrap();
    trip(&altium_pcbdoc::Altium.read(&bytes).unwrap())
}

fn kicad(name: &str) -> Trip {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/boards");
    let bytes = std::fs::read(boards.join(name)).unwrap();
    trip(&kicad_pcb::KiCad.read(&bytes).unwrap())
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn close(p: Point, (x, y): (f64, f64)) -> bool {
    near(p.x, x) && near(p.y, y)
}

/// The corners of a rectangle turned about its center.
fn turned((x, y): (f64, f64), (width, height): (f64, f64), degrees: f64) -> Vec<(f64, f64)> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
        .iter()
        .map(|(a, b)| (a * width, b * height))
        .map(|(a, b)| (x + a * cos - b * sin, y + a * sin + b * cos))
        .collect()
}

impl Trip {
    /// The filled areas on one side.
    fn areas(&self, side: Side) -> Vec<&Contour> {
        let on = |layer: &usize| self.back.layers[*layer].side == Some(side);
        self.back
            .graphics
            .iter()
            .filter_map(|g| match g {
                Graphic::Area { layer, contour, .. } if on(layer) => Some(contour),
                _ => None,
            })
            .collect()
    }

    /// How many strokes of one width there are on a side.
    fn lines(&self, side: Side, wide: f64) -> usize {
        self.back
            .graphics
            .iter()
            .filter(|g| {
                matches!(g, Graphic::Line { layer, width, .. }
                    if self.back.layers[*layer].side == Some(side) && near(*width, wide))
            })
            .count()
    }
}

fn is_polygon(contour: &Contour, corners: &[(f64, f64)]) -> bool {
    let starts: Vec<Point> = contour
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Line { from, .. } => Some(*from),
            Segment::Arc { .. } => None,
        })
        .collect();
    contour.segments.len() == corners.len()
        && corners.iter().all(|c| starts.iter().any(|p| close(*p, *c)))
}

/// The area of a closed contour of straight edges.
fn size(contour: &Contour) -> f64 {
    let points: Vec<Point> = contour
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Line { from, .. } => Some(*from),
            Segment::Arc { .. } => None,
        })
        .collect();
    let next = points.iter().cycle().skip(1);
    let twice: f64 = points
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    twice.abs() / 2.0
}

fn is_circle(contour: &Contour, at: (f64, f64), size: f64) -> bool {
    let turn: f64 = contour
        .segments
        .iter()
        .filter_map(Segment::sweep_deg)
        .map(f64::abs)
        .sum();
    near(turn, 360.0)
        && contour.segments.iter().all(|s| {
            matches!(s, Segment::Arc { center, radius, .. }
                if close(*center, at) && near(*radius, size))
        })
}

#[test]
fn filled_rectangles_come_back_at_any_turn() {
    let trip = altium("overlay-region-fill.PcbDoc");
    for (side, upright, slanted) in [
        (Side::Top, (23.0, 21.0), (35.0, 21.0)),
        (Side::Bottom, (23.0, 8.0), (35.0, 8.0)),
    ] {
        let areas = trip.areas(side);
        // The two rectangles, and the strips of the trapezoid, which is 7 mm high and has an
        // area of 56 mm2: 7 high, 10 wide below and 6 above.
        assert_eq!(areas.len(), 2 + 141, "{side:?}");
        let all: f64 = areas.iter().map(|a| size(a)).sum();
        assert!((all - (48.0 + 56.0)).abs() < 0.01, "{side:?}: {all}");
        for corners in [
            turned(upright, (6.0, 4.0), 0.0),
            turned(slanted, (6.0, 4.0), 30.0),
        ] {
            assert!(
                areas.iter().any(|a| is_polygon(a, &corners)),
                "{side:?}: {corners:?} is not in {areas:?}"
            );
        }
    }
    assert_eq!(trip.left_out, 0);
    let strokes = trip
        .back
        .graphics
        .iter()
        .filter(|g| !matches!(g, Graphic::Area { .. }));
    assert_eq!(strokes.count(), 0);
}

#[test]
fn filled_shapes_and_their_strokes_come_back() {
    let trip = kicad("k10-silk-filled.kicad_pcb");
    // README.txt counts from the corner of the board at (100, 100), with Y down.
    let at = |x: f64, y: f64| (100.0 + x, -(100.0 + y));
    let areas = trip.areas(Side::Top);
    // Four shapes that one element draws, and the two rectangles that the L is cut into.
    assert_eq!(areas.len(), 6, "{areas:?}");
    for (center, size) in [
        (at(24.0, 8.5), (8.0, 7.0)),
        // The one in U1.
        (at(23.5, 22.0), (3.0, 3.0)),
    ] {
        let corners = turned(center, size, 0.0);
        assert!(
            areas.iter().any(|a| is_polygon(a, &corners)),
            "{corners:?} is not in {areas:?}"
        );
    }
    for (center, radius) in [(at(36.0, 8.5), 3.0), (at(20.0, 22.0), 1.5)] {
        assert!(
            areas.iter().any(|a| is_circle(a, center, radius)),
            "{center:?} is not in {areas:?}"
        );
    }
    // The L has 42 mm2. The two triangles on the bottom, of 15 and 9 mm2, are strips.
    let top: f64 = areas
        .iter()
        .filter(|a| a.segments.iter().all(|s| s.sweep_deg().is_none()))
        .map(|a| size(a))
        .sum();
    assert!((top - (42.0 + 56.0 + 9.0)).abs() < 0.01, "{top}");
    let bottom: f64 = trip.areas(Side::Bottom).iter().map(|a| size(a)).sum();
    assert!((bottom - 24.0).abs() < 0.2, "{bottom}");
    assert_eq!(trip.left_out, 0);
    // The strokes of a filled rectangle, of an open one, and of a filled triangle.
    assert_eq!(trip.lines(Side::Top, 0.2), 4);
    assert_eq!(trip.lines(Side::Top, 0.25), 4);
    assert_eq!(trip.lines(Side::Bottom, 0.3), 3);
}

#[test]
fn paste_has_the_size_of_its_pad_and_its_margin() {
    let trip = altium("paste.PcbDoc");
    let paste: Vec<&Value> = trip
        .elements
        .iter()
        .filter(|e| e["type"] == "pcb_solder_paste")
        .collect();
    // The board's rule is -0.05 mm, B has 0.1 mm, and C gets none.
    let expected = [
        ("A", (15.0, 22.0), (1.9, 0.9)),
        ("B", (25.0, 22.0), (2.2, 1.2)),
        ("R1 pad 1", (24.2, 15.0), (0.7, 0.9)),
        ("R1 pad 2", (25.8, 15.0), (0.7, 0.9)),
    ];
    assert_eq!(paste.len(), expected.len(), "{paste:?}");
    let number = |e: &Value, key: &str| e[key].as_f64().unwrap();
    for (name, (x, y), (width, height)) in expected {
        let found = paste
            .iter()
            .find(|e| near(number(e, "x"), x) && near(number(e, "y"), y))
            .unwrap_or_else(|| panic!("{name}: {paste:?}"));
        assert_eq!(found["shape"], "rotated_rect", "{name}");
        assert_eq!(found["layer"], "top", "{name}");
        assert!(near(number(found, "width"), width), "{name}: {found}");
        assert!(near(number(found, "height"), height), "{name}: {found}");
        assert!(near(number(found, "ccw_rotation"), 0.0), "{name}: {found}");
    }
}

/// Our Altium board with its texts resolved, as `convert` reads it, after `change`.
fn owned(name: &str, change: impl FnOnce(&mut ReadOutcome)) -> Trip {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let bytes = std::fs::read(boards.join(name)).unwrap();
    let mut read = altium_pcbdoc::Altium.read(&bytes).unwrap();
    altium_pcbdoc::special_strings::resolve_texts(&mut read.board, &[]);
    change(&mut read);
    trip(&read)
}

/// The part of each drawing that was read back.
fn parts(board: &Board) -> Vec<Option<&str>> {
    board
        .graphics
        .iter()
        .map(|g| match g {
            Graphic::Line { owner, .. }
            | Graphic::Arc { owner, .. }
            | Graphic::Path { owner, .. }
            | Graphic::Area { owner, .. } => owner.as_deref(),
        })
        .collect()
}

/// The part of the straight line between these two points.
fn part_of_line(board: &Board, a: (f64, f64), b: (f64, f64)) -> Option<Option<&str>> {
    board.graphics.iter().find_map(|g| match g {
        Graphic::Line {
            from, to, owner, ..
        } if close(*from, a) && close(*to, b) || close(*from, b) && close(*to, a) => {
            Some(owner.as_deref())
        }
        _ => None,
    })
}

#[test]
fn drawings_keep_their_parts() {
    // README.txt: R1 and R3 each have a silkscreen line; two other lines belong to no part.
    let trip = owned("small-board.PcbDoc", |_| {});
    for (part, a, b) in [
        (Some("R1"), (24.0, 15.8), (26.0, 15.8)),
        (Some("R3"), (36.0, 8.8), (38.0, 8.8)),
        (None, (5.0, 27.0), (45.0, 27.0)),
        (None, (10.0, 4.0), (40.0, 4.0)),
    ] {
        assert_eq!(part_of_line(&trip.back, a, b), Some(part), "{a:?}");
    }
}

#[test]
fn the_text_of_a_part_keeps_its_part() {
    // README.txt: the board's text "R1" and its silkscreen line belong to R1.
    let name = "one-resistor-silkscreen.PcbDoc";
    let trip = owned(name, |_| {});
    let found = parts(&trip.back);
    assert!(found.len() > 1, "{found:?}");
    assert!(found.iter().all(|p| *p == Some("R1")), "{found:?}");

    // The same text as a free one: only the line is R1's.
    let trip = owned(name, |read| read.board.texts[0].component = None);
    let found = parts(&trip.back);
    assert_eq!(found.iter().filter(|p| **p == Some("R1")).count(), 1);
    assert!(found.contains(&None), "{found:?}");
    let line = part_of_line(&trip.back, (24.0, 15.8), (26.0, 15.8));
    assert_eq!(line, Some(Some("R1")));
}
