//! Circuit JSON in, KiCad and Circuit JSON out: every Circuit JSON test board of ours goes
//! through the neutral document and each writer, and is read back. The first tests compare each
//! object with the first read; the rest check numbers that the boards' README.txt records.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "kicad", feature = "tscircuit"))]
use board_model::{Board, Contour, CopperItem, Graphic, Hole, PadShape, Point, Segment, Side};
use dutchman_board_core::Note;
use std::path::{Path, PathBuf};
use tscircuit_json::CircuitJson;

#[path = "support/board_difference.rs"]
mod board_difference;
#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{
    area_and_edge, close, files, near, same_angle, same_contour, to_segment, Target, Trip,
    TOLERANCE,
};

const BOTH: [Target; 2] = [Target::Kicad, Target::Circuit];

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every Circuit JSON test board of ours, by path.
fn boards() -> Vec<PathBuf> {
    [
        "crates/tscircuit-json/tests",
        "crates/dutchman-electronics/tests",
        "board-format/crates/dutchman-board-format-tscircuit/tests",
    ]
    .iter()
    .flat_map(|folder| files(&root().join(folder), ".circuit.json"))
    .collect()
}

/// One board of a file, by its one-based place in it.
fn trip(path: &Path, board: usize, target: Target) -> Trip {
    let label = format!("{} board {board}", path.display());
    let read = CircuitJson
        .read_board(&std::fs::read(path).unwrap(), Some(&board.to_string()))
        .unwrap_or_else(|e| panic!("{label}: read: {e}"));
    neutral_round_trip::trip(&label, read, target)
}

/// A board of the reader's own test folder.
fn named(name: &str, target: Target) -> Trip {
    let path = format!("crates/tscircuit-json/tests/boards/{name}.circuit.json");
    trip(&root().join(path), 1, target)
}

/// Every board of every file; a panel holds more than one.
fn every(target: Target) -> Vec<Trip> {
    let mut trips = Vec::new();
    for path in boards() {
        let elements: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let count = elements.iter().filter(|e| e["type"] == "pcb_board").count();
        assert!(count > 0, "{}: no board", path.display());
        trips.extend((1..=count).map(|board| trip(&path, board, target)));
    }
    trips
}

/// The silkscreen of a board: strokes with their side and width, and filled areas with theirs.
type Ink = (Vec<(Side, f64, Segment)>, Vec<(Side, Contour)>);

fn ink(board: &Board) -> Ink {
    let side = |layer: usize| board.layers[layer].side.unwrap();
    let (mut strokes, mut areas) = (Vec::new(), Vec::new());
    for graphic in &board.graphics {
        match graphic {
            Graphic::Line {
                layer,
                from,
                to,
                width,
                ..
            } if from == to => {
                areas.push((side(*layer), neutral_round_trip::dot(*from, *width)));
            }
            Graphic::Line {
                layer,
                from,
                to,
                width,
                ..
            } => {
                let line = Segment::Line {
                    from: *from,
                    to: *to,
                };
                strokes.push((side(*layer), *width, line));
            }
            Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => {
                let arc = Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                };
                strokes.push((side(*layer), *width, arc));
            }
            Graphic::Path {
                layer,
                contour,
                width,
                ..
            } => {
                let pieces = contour.segments.iter().cloned();
                strokes.extend(pieces.map(|s| (side(*layer), *width, s)));
            }
            Graphic::Area {
                layer,
                contour,
                holes,
                ..
            } => {
                assert!(holes.is_empty());
                areas.push((side(*layer), contour.clone()));
            }
        }
    }
    (strokes, areas)
}

/// Points along a piece, both ends included.
fn points(piece: &Segment) -> Vec<Point> {
    const PARTS: u32 = 16;
    (0..=PARTS)
        .map(|i| {
            let t = f64::from(i) / f64::from(PARTS);
            match piece {
                Segment::Line { from, to } => {
                    at(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
                }
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let sweep = piece.sweep_deg().unwrap();
                    let (sin, cos) = (start_deg + sweep * t).to_radians().sin_cos();
                    at(center.x + radius * cos, center.y + radius * sin)
                }
            }
        })
        .collect()
}

/// Whether every stroke of `some` lies on strokes of `others` with the same side and width.
fn drawn_in(some: &Ink, others: &Ink) -> Result<(), String> {
    for (side, width, piece) in &some.0 {
        let near_one = |p: &Point| {
            others
                .0
                .iter()
                .any(|(s, w, o)| s == side && near(*w, *width) && to_segment(*p, o) <= TOLERANCE)
        };
        if !points(piece).iter().all(near_one) {
            return Err(format!("{side:?} {width} {piece:?}"));
        }
    }
    Ok(())
}

/// The silkscreen comes back whole, whatever the notes say, and nothing is drawn beside it.
fn check_ink(trip: &Trip) {
    let (from, to) = (ink(&trip.source), ink(&trip.back));
    if let Err(lost) = drawn_in(&from, &to) {
        panic!("{}: silkscreen did not come back: {lost}", trip.label);
    }
    if let Err(extra) = drawn_in(&to, &from) {
        panic!("{}: silkscreen not in the source: {extra}", trip.label);
    }
    assert_eq!(from.1.len(), to.1.len(), "{}: filled areas", trip.label);
    for (side, area) in &from.1 {
        assert!(
            to.1.iter().any(|(s, a)| s == side && same_contour(area, a)),
            "{}: {area:?}",
            trip.label
        );
    }
}

#[test]
fn every_board_survives_kicad_or_says_what_it_lost() {
    for trip in every(Target::Kicad) {
        trip.check();
        check_ink(&trip);
    }
}

#[test]
fn every_board_survives_circuit_json_or_says_what_it_lost() {
    for trip in every(Target::Circuit) {
        trip.check();
        check_ink(&trip);
    }
}

#[test]
fn what_the_shared_checks_leave_out_is_kept_or_named_too() {
    for target in BOTH {
        for trip in every(target) {
            board_difference::check_the_rest(&trip);
        }
    }
}

/// Circuit JSON goes on to KiCad, and KiCad to Circuit JSON and to KiCad a second time.
#[test]
fn what_comes_back_goes_on_without_a_silent_loss() {
    for target in BOTH {
        for trip in every(target) {
            board_difference::check_the_next_trip(&trip);
        }
    }
}

#[test]
fn every_test_board_is_in_the_list() {
    let names: Vec<String> = boards()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    for name in [
        "outline-only",
        "holes-cutout",
        "traces-vias",
        "silkscreen",
        "components",
        "shaped-outline",
        "four-layer",
        "feature-sweep",
        "panel",
        "board",
        "envelope",
        "parts",
    ] {
        let name = format!("{name}.circuit.json");
        assert_eq!(names.iter().filter(|n| **n == name).count(), 1, "{name}");
    }
    assert_eq!(names.len(), 12, "{names:?}");
}

/// A board of the reader's own folder after a change to its elements.
fn changed(name: &str, target: Target, change: impl Fn(&mut Vec<serde_json::Value>)) -> Trip {
    let path = root().join(format!(
        "crates/tscircuit-json/tests/boards/{name}.circuit.json"
    ));
    let mut elements = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    change(&mut elements);
    let bytes = serde_json::to_vec(&elements).unwrap();
    let read = CircuitJson.read_board(&bytes, None).unwrap();
    neutral_round_trip::trip(name, read, target)
}

#[test]
fn strokes_without_a_length_do_not_stop_a_board() {
    for target in BOTH {
        // The glyph of each angle bracket repeats a point, inside its other strokes.
        let trip = changed("silkscreen", target, |elements| {
            let text = elements
                .iter_mut()
                .find(|e| e["type"] == "pcb_silkscreen_text")
                .unwrap();
            text["text"] = "A<B>C".into();
        });
        let empty = |g: &Graphic| matches!(g, Graphic::Line { from, to, .. } if from == to);
        let places: Vec<usize> = (0..trip.source.graphics.len())
            .filter(|i| empty(&trip.source.graphics[*i]))
            .collect();
        assert!(!places.is_empty());
        for i in places {
            let path = format!("/graphics/{i}");
            assert!(!trip.is_lost(&path), "{target:?}: {i}");
            let said =
                |n: &Note| n.code == "target.intent_flattened" && n.field_paths.contains(&path);
            assert!(trip.notes.iter().any(said), "{target:?}: {i}");
        }
        check_ink(&trip);

        // A trace that lists a point twice keeps its real piece, and gets no track of no length.
        let trip = changed("traces-vias", target, |elements| {
            let trace = elements.iter_mut().find(|e| e["type"] == "pcb_trace");
            let route = trace.unwrap()["route"].as_array_mut().unwrap();
            route.insert(1, route[0].clone());
        });
        let tracks = |b: &Board| {
            let track = |c: &&CopperItem| matches!(c, CopperItem::Track { .. });
            b.copper.iter().filter(track).count()
        };
        assert_eq!((tracks(&trip.source), tracks(&trip.back)), (1, 1));
    }
}

/// Smallest and largest x and y of a contour's straight edges.
fn bounds(c: &Contour) -> (Point, Point) {
    let (mut low, mut high) = (at(f64::MAX, f64::MAX), at(f64::MIN, f64::MIN));
    for s in &c.segments {
        let Segment::Line { from, to } = s else {
            continue;
        };
        for p in [from, to] {
            low = at(low.x.min(p.x), low.y.min(p.y));
            high = at(high.x.max(p.x), high.y.max(p.y));
        }
    }
    (low, high)
}

fn is_round(c: &Contour, middle: Point, wanted: f64) -> bool {
    c.segments.iter().all(
        |s| matches!(s, Segment::Arc { center, radius, .. } if close(*center, middle) && near(*radius, wanted)),
    )
}

#[test]
fn outlines_and_holes_keep_their_recorded_numbers() {
    for target in BOTH {
        for (name, half, thick) in [
            ("outline-only", at(25.0, 15.0), 1.6),
            ("holes-cutout", at(25.0, 15.0), 1.6),
            ("components", at(30.0, 20.0), 1.6),
            ("feature-sweep/feature-sweep", at(50.0, 40.0), 2.0),
        ] {
            let back = named(name, target).back;
            let (low, high) = bounds(&back.outline.outer);
            assert!(close(low, at(-half.x, -half.y)), "{name} {target:?}");
            assert!(close(high, half), "{name} {target:?}");
            assert!(near(back.thickness.unwrap(), thick), "{name} {target:?}");
        }

        let cutouts = named("holes-cutout", target).back.outline.cutouts;
        assert_eq!(cutouts.len(), 2, "{target:?}");
        assert!(cutouts.iter().any(|c| is_round(c, at(-15.0, 0.0), 1.5)));
        assert!(cutouts.iter().any(|c| {
            let (low, high) = bounds(c);
            close(low, at(5.0, -5.0)) && close(high, at(15.0, 5.0))
        }));

        // An L of 40 by 15 and 20 by 15, with a 2 mm hole.
        let outline = named("shaped-outline", target).back.outline;
        assert!(near(area_and_edge(&outline.outer).0, 900.0), "{target:?}");
        assert_eq!(outline.cutouts.len(), 1);
        assert!(is_round(&outline.cutouts[0], at(10.0, 10.0), 1.0));

        // Each board of the panel keeps its place and its own hole.
        let panel = "crates/tscircuit-json/tests/boards/feature-sweep/panel.circuit.json";
        for (board, x, radius) in [(1, -15.0, 1.0), (2, 15.0, 1.5)] {
            let outline = trip(&root().join(panel), board, target).back.outline;
            let (low, high) = bounds(&outline.outer);
            assert!(close(low, at(x - 10.0, -10.0)), "{target:?} {board}");
            assert!(close(high, at(x + 10.0, 10.0)), "{target:?} {board}");
            assert_eq!(outline.cutouts.len(), 1);
            assert!(is_round(&outline.cutouts[0], at(x, 0.0), radius));
        }
    }
}

#[test]
fn traces_and_vias_keep_their_recorded_numbers() {
    let track = |back: &Board, a: Point, b: Point, wide: f64, on: Side| {
        let same = |c: &&CopperItem| {
            matches!(c, CopperItem::Track { layer, from, to, width, .. }
                if ((close(*from, a) && close(*to, b)) || (close(*from, b) && close(*to, a)))
                    && near(*width, wide)
                    && back.layers[*layer].side == Some(on))
        };
        back.copper.iter().filter(same).count()
    };
    let via = |back: &Board, place: Point, outer: f64, hole: f64| {
        let same = |c: &&CopperItem| {
            matches!(c, CopperItem::Via { at, diameter, drill, layers: None, .. }
                if close(*at, place) && near(*diameter, outer) && near(*drill, hole))
        };
        back.copper.iter().filter(same).count()
    };
    for target in BOTH {
        for name in ["traces-vias", "four-layer"] {
            let back = named(name, target).back;
            let ends = (at(-11.175, 0.0), at(11.175, 0.0));
            assert_eq!(track(&back, ends.0, ends.1, 0.15, Side::Top), 1, "{name}");
        }
        let back = named("traces-vias", target).back;
        assert_eq!(via(&back, at(0.0, 8.0), 0.6, 0.3), 1, "{target:?}");

        // The trace changes sides at its via, which the file lists twice and we keep once.
        let back = named("feature-sweep/feature-sweep", target).back;
        let (a, b, c) = (at(10.0, 0.0), at(20.0, 0.0), at(30.0, 0.0));
        assert_eq!(track(&back, a, b, 0.4, Side::Top), 1, "{target:?}");
        assert_eq!(track(&back, b, c, 0.4, Side::Bottom), 1, "{target:?}");
        assert_eq!(via(&back, b, 1.3, 0.7), 1, "{target:?}");
        assert_eq!(via(&back, at(35.0, 0.0), 1.0, 0.5), 1, "{target:?}");
    }
}

#[test]
fn parts_keep_their_recorded_places() {
    for target in BOTH {
        let trip = named("components", target);
        if target == Target::Circuit {
            // R1, C1, and R2 are written as typed parts, which keeps their kind.
            for (i, part) in trip.source.components.iter().enumerate() {
                let typed = ["R1", "C1", "R2"].contains(&part.designator.as_str());
                let kind = format!("/boards/board/components/component-{i}/properties/source_kind");
                assert_eq!(trip.is_lost(&kind), !typed, "{kind}");
            }
        }
        let back = trip.back;
        let parts = [
            ("R1", at(-20.0, 10.0), 0.0, Side::Top),
            ("C1", at(-20.0, 0.0), 90.0, Side::Top),
            ("U1", at(0.0, 5.0), 0.0, Side::Top),
            ("J1", at(15.0, -10.0), 0.0, Side::Top),
            ("D1", at(20.0, 10.0), 0.0, Side::Top),
            ("R2", at(0.0, -12.0), 0.0, Side::Bottom),
        ];
        assert_eq!(back.components.len(), parts.len(), "{target:?}");
        for (name, place, turn, side) in parts {
            let part = back
                .components
                .iter()
                .find(|c| c.designator == name)
                .unwrap();
            assert!(close(part.at, place), "{target:?}: {part:?}");
            assert_eq!(part.side, side, "{target:?}: {name}");
            // The export states the turn of the bottom part in its own way.
            if side == Side::Top {
                assert!(same_angle(part.rotation_deg, turn, 360.0), "{name}");
            }
        }
        // The header's four pins, 2.54 mm apart, with 1 mm plated holes.
        let mut pins: Vec<f64> = Vec::new();
        for item in &back.copper {
            if let CopperItem::Pad {
                at: place,
                owner,
                hole: Some(Hole::Round { diameter }),
                plated: true,
                ..
            } = item
            {
                assert_eq!(owner.as_deref(), Some("J1"));
                assert!(near(*diameter, 1.0) && near(place.y, -10.0));
                pins.push(place.x);
            }
        }
        pins.sort_by(f64::total_cmp);
        assert_eq!(pins.len(), 4, "{target:?}");
        for (pin, x) in pins.iter().zip([11.19, 13.73, 16.27, 18.81]) {
            assert!(near(*pin, x), "{target:?}: {pins:?}");
        }
    }
}

#[test]
fn every_pad_shape_keeps_its_recorded_numbers() {
    let slot = |hole: &Hole, turn: f64, wanted: f64| {
        matches!(hole, Hole::Slot { width, length, rotation_deg }
            if near(*width, 1.0) && near(*length, 3.0)
                && same_angle(turn + rotation_deg, wanted, 180.0))
    };
    for target in BOTH {
        let back = named("feature-sweep/feature-sweep", target).back;
        let pad = |x: f64, y: f64| {
            let here =
                |c: &&CopperItem| matches!(c, CopperItem::Pad { at: p, .. } if close(*p, at(x, y)));
            let found: Vec<_> = back.copper.iter().filter(here).collect();
            let [CopperItem::Pad {
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                plated,
                ..
            }] = found.as_slice()
            else {
                panic!("{target:?}: ({x}, {y}): {found:?}")
            };
            assert_eq!(*plated, hole.is_some());
            (*shape, *size_x, *size_y, *rotation_deg, *hole)
        };
        // KiCad may turn a pad by a quarter and exchange its width and height.
        let sized = |(_, w, h, turn, _): (PadShape, f64, f64, f64, Option<Hole>), x, y, r: f64| {
            (near(w, x) && near(h, y) && same_angle(turn, r, 180.0))
                || (near(w, y) && near(h, x) && same_angle(turn, r + 90.0, 180.0))
        };
        let circle = pad(-40.0, 15.0);
        assert!(near(circle.1, 2.0) && near(circle.2, 2.0), "{circle:?}");
        assert!(matches!(circle.4, Some(Hole::Round { diameter }) if near(diameter, 1.0)));
        for (x, w, h, turn) in [(-30.0, 2.0, 4.0, 90.0), (-20.0, 4.0, 2.0, 0.0)] {
            let pill = pad(x, 15.0);
            assert!(sized(pill, w, h, 0.0), "{target:?}: {pill:?}");
            assert!(slot(&pill.4.unwrap(), pill.3, turn), "{target:?}: {pill:?}");
        }
        let round = pad(-10.0, 15.0);
        assert!(round.0 == PadShape::Rectangle && sized(round, 4.0, 3.0, 30.0));
        assert!(matches!(round.4, Some(Hole::Round { diameter }) if near(diameter, 1.0)));
        // 1 by 3 before both turn by 30 degrees, so the slot runs along 120.
        let long = pad(0.0, 15.0);
        assert!(long.0 == PadShape::Rectangle && sized(long, 5.0, 4.0, 30.0));
        assert!(
            slot(&long.4.unwrap(), long.3, 120.0),
            "{target:?}: {long:?}"
        );

        for (x, turn) in [(-40.0, 30.0), (-30.0, 0.0), (-20.0, 45.0)] {
            let surface = pad(x, 2.0);
            assert!(sized(surface, 4.0, 2.0, turn), "{target:?}: {surface:?}");
            assert!(surface.4.is_none());
        }

        // The triangle, and the square of 16 mm2 with its hole half a millimeter off its middle.
        let drawn = |low: Point, high: Point, area: f64| {
            let found = back.copper.iter().filter_map(|c| match c {
                CopperItem::PolygonPad {
                    shapes, hole, at, ..
                } => shapes
                    .iter()
                    .find(|s| {
                        let (a, b) = bounds(s);
                        close(a, low) && close(b, high) && near(area_and_edge(s).0, area)
                    })
                    .map(|_| (*hole, *at)),
                _ => None,
            });
            let found: Vec<_> = found.collect();
            assert_eq!(found.len(), 1, "{target:?}: {low:?}");
            found[0]
        };
        assert!(drawn(at(-12.0, 0.0), at(-8.0, 4.0), 8.0).0.is_none());
        let (hole, place) = drawn(at(-42.0, -14.0), at(-38.0, -10.0), 16.0);
        assert!(matches!(hole, Some(Hole::Round { diameter }) if near(diameter, 1.0)));
        assert!(close(place, at(-39.5, -12.0)), "{target:?}: {place:?}");
    }
}

#[test]
fn pours_keep_their_recorded_layer_and_size() {
    for target in BOTH {
        let trip = named("feature-sweep/feature-sweep", target);
        let inner = match target {
            Target::Kicad => "In1.Cu",
            Target::Circuit => "inner1",
        };
        let front = match target {
            Target::Kicad => "F.Cu",
            Target::Circuit => "top",
        };
        // 0.2 mm inside the requested rectangles.
        for (layer, low, high) in [
            (inner, at(5.2, -24.8), at(24.8, -15.2)),
            (front, at(28.2, -24.8), at(42.8, -15.2)),
        ] {
            let same = |c: &&CopperItem| {
                matches!(c, CopperItem::Region { layer: l, contour, holes, .. }
                    if trip.back.layers[*l].name == layer
                        && holes.is_empty()
                        && close(bounds(contour).0, low)
                        && close(bounds(contour).1, high)
                        && near(area_and_edge(contour).0, (high.x - low.x) * (high.y - low.y)))
            };
            let found = trip.back.copper.iter().filter(same).count();
            assert_eq!(found, 1, "{target:?}: {layer}");
        }
        let nets: Vec<_> = trip
            .back
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Region { .. }))
            .map(CopperItem::net)
            .collect();
        assert_eq!(nets, [Some("GND"); 2], "{target:?}");
    }
}

#[test]
fn silkscreen_keeps_its_recorded_numbers() {
    for target in BOTH {
        let (strokes, _) = ink(&named("silkscreen", target).back);
        let on_ink = |p: Point, wide: f64| {
            strokes
                .iter()
                .any(|(s, w, o)| *s == Side::Top && near(*w, wide) && to_segment(p, o) <= TOLERANCE)
        };
        for x in [-20.0, 0.0, 20.0] {
            assert!(on_ink(at(x, -10.0), 0.2), "{target:?}: line at {x}");
        }
        for corner in [
            at(-18.0, -2.0),
            at(-12.0, -2.0),
            at(-12.0, 2.0),
            at(-18.0, 2.0),
        ] {
            assert!(on_ink(corner, 0.15), "{target:?}: {corner:?}");
        }
        for step in 0..12 {
            let (sin, cos) = (f64::from(step) * 30.0).to_radians().sin_cos();
            let p = at(15.0 + 3.0 * cos, 3.0 * sin);
            assert!(on_ink(p, 0.15), "{target:?}: circle at {p:?}");
        }

        // A filled rectangle of 24 mm2, and one with corners of radius 1 drawn 0.2 wide.
        let (strokes, areas) = ink(&named("feature-sweep/feature-sweep", target).back);
        let [(Side::Top, area)] = areas.as_slice() else {
            panic!("{target:?}: {areas:?}")
        };
        assert!(close(bounds(area).0, at(12.0, 26.0)) && close(bounds(area).1, at(18.0, 30.0)));
        let half = std::f64::consts::FRAC_1_SQRT_2;
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = at(25.0 + x * (2.0 + half), 28.0 + y * (1.0 + half));
            assert!(
                strokes
                    .iter()
                    .any(|(_, w, o)| near(*w, 0.2) && to_segment(p, o) <= TOLERANCE),
                "{target:?}: corner at {p:?}"
            );
        }
    }
}

#[test]
fn every_board_keeps_its_preferred_track_width_in_circuit_json() {
    // No test board of a file states the width, so we add one made of elements.
    let elements = serde_json::json!([{"type": "pcb_board", "pcb_board_id": "b",
        "center": {"x": 0, "y": 0}, "width": 20, "height": 10, "thickness": 1.6, "num_layers": 2,
        "default_nominal_trace_width": 0.15}]);
    let read = CircuitJson
        .read_board(&serde_json::to_vec(&elements).unwrap(), Some("1"))
        .unwrap();
    let mut trips = every(Target::Circuit);
    trips.push(neutral_round_trip::trip(
        "a board that states a width",
        read,
        Target::Circuit,
    ));
    let stated = trips.iter().filter(|t| !t.source.design_rules.is_empty());
    assert!(stated.clone().count() > 0);
    for trip in stated {
        assert_eq!(
            trip.back.design_rules, trip.source.design_rules,
            "{}",
            trip.label
        );
    }
}
