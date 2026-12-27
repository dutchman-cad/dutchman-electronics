//! IPC-2581 files in, KiCad and Circuit JSON out: every IPC-2581 test file of our own goes
//! through the neutral document and each writer, and is read back. The first tests compare each
//! object with the first read; the rest check numbers that the README.txt files record. Page
//! coordinates (X, Y) of those files are model coordinates (100 + X, -(100 + Y)).
//! `docs/neutral-format/ipc2581-end-to-end.md` lists what is kept.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "ipc2581", feature = "kicad", feature = "tscircuit"))]
use board_model::{
    Board, Contour, CopperItem, Graphic, Hole, InputFormat, LayerKind, PadShape, Point, Segment,
    Side,
};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

#[path = "support/board_difference.rs"]
mod board_difference;
#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{
    area_and_edge, close, files, near, same_angle, same_contour, to_segment, Target, Trip,
    TOLERANCE,
};

const BOTH: [Target; 2] = [Target::Kicad, Target::Circuit];

/// Every committed IPC-2581 test file, by path.
fn boards() -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ipc2581/tests/boards");
    files(&folder, ".xml")
}

fn trip(path: &Path, target: Target) -> Trip {
    let label = path.display().to_string();
    let read = ipc2581::Ipc2581
        .read(&std::fs::read(path).unwrap())
        .unwrap_or_else(|e| panic!("{label}: read: {e}"));
    neutral_round_trip::trip(&label, read, target)
}

/// One of our files, by its name without the extension.
fn named(name: &str, target: Target) -> Trip {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ipc2581/tests/boards");
    trip(&folder.join(format!("{name}.xml")), target)
}

/// A point of a README.txt, which counts from the board's top left corner with Y down.
fn at(x: f64, y: f64) -> Point {
    Point {
        x: 100.0 + x,
        y: -(100.0 + y),
    }
}

fn side(board: &Board, layer: usize) -> Option<Side> {
    board.layers[layer].side
}

/// The name of a check, and the check.
type Check<'a> = (&'a str, fn(&Trip));

/// Runs the checks on every file, and names every file that fails and not only the first.
fn every_board(target: Target, checks: &[Check]) {
    let mut failed = Vec::new();
    for path in boards() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let Ok(there_and_back) = catch_unwind(|| trip(&path, target)) else {
            failed.push(format!("{name}: the trip"));
            continue;
        };
        for (what, check) in checks {
            if catch_unwind(AssertUnwindSafe(|| check(&there_and_back))).is_err() {
                failed.push(format!("{name}: {what}"));
            }
        }
    }
    assert!(failed.is_empty(), "{target:?}: {failed:#?}");
}

#[test]
fn every_board_survives_kicad_or_says_what_it_lost() {
    every_board(
        Target::Kicad,
        &[
            ("objects", Trip::check),
            ("drawings", Trip::check_drawings_exactly),
        ],
    );
}

#[test]
fn every_board_survives_circuit_json_or_says_what_it_lost() {
    every_board(Target::Circuit, &[("objects", Trip::check)]);
}

#[test]
fn what_the_shared_checks_leave_out_is_kept_or_named_too() {
    for target in BOTH {
        every_board(target, &[("the rest", board_difference::check_the_rest)]);
    }
}

/// Circuit JSON goes on to KiCad, and KiCad to Circuit JSON and to KiCad a second time.
#[test]
fn what_comes_back_goes_on_without_a_silent_loss() {
    for target in BOTH {
        every_board(
            target,
            &[("the next trip", board_difference::check_the_next_trip)],
        );
    }
}

#[test]
fn every_file_has_its_numbers_beside_it() {
    let boards = boards();
    assert_eq!(boards.len(), 13, "{boards:?}");
    for path in boards {
        let numbers = path.with_extension("README.txt");
        assert!(numbers.is_file(), "{}", numbers.display());
    }
}

/// A closed contour of straight edges through these README points.
fn polygon(corners: &[(f64, f64)]) -> Contour {
    let next = corners.iter().cycle().skip(1);
    Contour {
        segments: corners
            .iter()
            .zip(next)
            .map(|(a, b)| Segment::Line {
                from: at(a.0, a.1),
                to: at(b.0, b.1),
            })
            .collect(),
    }
}

fn on_edge(p: Point, contour: &Contour) -> bool {
    contour
        .segments
        .iter()
        .any(|s| to_segment(p, s) <= TOLERANCE)
}

/// Whether the contour is a whole circle.
fn is_circle(contour: &Contour, center: Point, radius: f64) -> bool {
    let (area, edge) = area_and_edge(contour);
    let round = |step: u32| {
        let (sin, cos) = (f64::from(step) * 30.0).to_radians().sin_cos();
        on_edge(
            Point {
                x: center.x + radius * cos,
                y: center.y + radius * sin,
            },
            contour,
        )
    };
    (0..12).all(round) && (area - std::f64::consts::PI * radius * radius).abs() <= edge * TOLERANCE
}

#[test]
fn outlines_keep_their_recorded_numbers() {
    for target in BOTH {
        let back = named("k10-empty-outline", target).back;
        let whole = polygon(&[(0.0, 0.0), (50.0, 0.0), (50.0, 30.0), (0.0, 30.0)]);
        assert!(same_contour(&back.outline.outer, &whole), "{target:?}");
        assert!(back.outline.cutouts.is_empty(), "{target:?}");
        assert!(near(back.thickness.unwrap(), 1.6), "{target:?}");

        // The top right corner has a radius of 4 about (46, 4).
        let back = named("k10-outline-shapes", target).back;
        let (area, edge) = area_and_edge(&back.outline.outer);
        assert!((area - 1496.566).abs() <= edge * TOLERANCE, "{area}");
        let half = 4.0 * std::f64::consts::FRAC_1_SQRT_2;
        for p in [at(46.0, 0.0), at(46.0 + half, 4.0 - half), at(50.0, 4.0)] {
            assert!(on_edge(p, &back.outline.outer), "{target:?}: {p:?}");
        }
        let cutouts = &back.outline.cutouts;
        assert_eq!(cutouts.len(), 3, "{target:?}");
        let rectangle = polygon(&[(20.0, 10.0), (28.0, 10.0), (28.0, 14.0), (20.0, 14.0)]);
        let triangle = polygon(&[(35.0, 20.0), (42.0, 20.0), (38.5, 26.0)]);
        for shape in [rectangle, triangle] {
            assert!(cutouts.iter().any(|c| same_contour(c, &shape)));
        }
        let circle = |c: &Contour| is_circle(c, at(10.0, 15.0), 1.5);
        assert!(cutouts.iter().any(circle), "{target:?}");
    }
}

/// The names of the layers that the one via at this place joins; none for a through via.
fn span_of(board: &Board, place: Point, size: (f64, f64), named: &str) -> Vec<String> {
    let here = |c: &&CopperItem| matches!(c, CopperItem::Via { at, .. } if close(*at, place));
    let found: Vec<_> = board.copper.iter().filter(here).collect();
    let [CopperItem::Via {
        net,
        diameter,
        drill,
        layers,
        ..
    }] = found.as_slice()
    else {
        panic!("{place:?}: {found:?}")
    };
    assert!(near(*diameter, size.0) && near(*drill, size.1), "{place:?}");
    assert_eq!(net.as_deref(), Some(named), "{place:?}");
    let mut names: Vec<String> = layers
        .map(|(a, z)| [a, z].map(|l| board.layers[l].name.clone()).to_vec())
        .unwrap_or_default();
    names.sort();
    names
}

/// The four copper layers of a target, top to bottom.
fn four_layers(target: Target) -> [&'static str; 4] {
    match target {
        Target::Kicad => ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"],
        Target::Circuit => ["top", "inner1", "inner2", "bottom"],
    }
}

fn sorted(a: &str, b: &str) -> Vec<String> {
    let mut pair = vec![a.to_string(), b.to_string()];
    pair.sort();
    pair
}

#[test]
fn tracks_arcs_and_vias_keep_their_recorded_numbers() {
    for target in BOTH {
        let back = named("k10-one-track-arc-via", target).back;
        for (a, z, wide, on, name) in [
            (at(10.0, 10.0), at(20.0, 10.0), 0.5, Side::Top, "SIG"),
            (at(10.0, 20.0), at(30.0, 20.0), 0.4, Side::Bottom, "GND"),
        ] {
            let found = back.copper.iter().filter(|c| {
                matches!(c, CopperItem::Track { layer, from, to, width, net }
                    if ((close(*from, a) && close(*to, z)) || (close(*from, z) && close(*to, a)))
                        && near(*width, wide)
                        && side(&back, *layer) == Some(on)
                        && net.as_deref() == Some(name))
            });
            assert_eq!(found.count(), 1, "{target:?} {name}");
        }
        let through = span_of(&back, at(40.0, 20.0), (0.8, 0.4), "GND");
        assert!(through.is_empty(), "{target:?}: {through:?}");
    }
    // A quarter circle of radius 5 from (30, 10) to (35, 15), kept as an arc by KiCad.
    let back = named("k10-one-track-arc-via", Target::Kicad).back;
    let arcs: Vec<_> = back
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::TrackArc { .. }))
        .collect();
    let [CopperItem::TrackArc {
        center,
        radius,
        start_deg,
        end_deg,
        width,
        net,
        ..
    }] = arcs.as_slice()
    else {
        panic!("{arcs:?}")
    };
    assert!(close(*center, at(30.0, 15.0)) && near(*radius, 5.0) && near(*width, 0.3));
    assert!(same_angle(*start_deg, 0.0, 360.0) && same_angle(*end_deg, 90.0, 360.0));
    assert_eq!(net.as_deref(), Some("SIG"));
}

#[test]
fn vias_keep_their_recorded_layers() {
    for target in BOTH {
        let [front, first, second, _] = four_layers(target);
        let back = named("k10-via-tenting-spans", target).back;
        for (x, layers) in [
            (5.0, Vec::new()),
            (10.0, Vec::new()),
            (15.0, Vec::new()),
            (20.0, Vec::new()),
            (25.0, Vec::new()),
            (30.0, sorted(front, first)),
            (35.0, sorted(first, second)),
        ] {
            let got = span_of(&back, at(x, 15.0), (0.8, 0.4), "SIG");
            assert_eq!(got, layers, "{target:?} {x}");
        }
        let vias = back
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Via { .. }));
        assert_eq!(vias.count(), 7, "{target:?}");
    }
}

/// The lowest and highest corner of a contour of straight edges.
fn bounds(contour: &Contour) -> (Point, Point) {
    let (mut low, mut high) = (
        Point {
            x: f64::MAX,
            y: f64::MAX,
        },
        Point {
            x: f64::MIN,
            y: f64::MIN,
        },
    );
    for s in &contour.segments {
        let Segment::Line { from, to } = s else {
            panic!("{s:?}")
        };
        for p in [from, to] {
            low = Point {
                x: low.x.min(p.x),
                y: low.y.min(p.y),
            };
            high = Point {
                x: high.x.max(p.x),
                y: high.y.max(p.y),
            };
        }
    }
    (low, high)
}

/// Every via is on the net of the four planes, which stop 1 mm inside the board's edge.
#[test]
fn planes_and_protected_vias_keep_their_recorded_numbers() {
    for target in BOTH {
        let trip = named("k10-via-fill", target);
        let names = four_layers(target);
        for (x, y) in [(10.0, 10.0), (20.0, 10.0), (30.0, 10.0), (10.0, 20.0)] {
            let through = span_of(&trip.back, at(x, y), (0.6, 0.3), "GND");
            assert!(through.is_empty(), "{target:?} {x} {y}: {through:?}");
        }
        let blind = span_of(&trip.back, at(20.0, 20.0), (0.6, 0.3), "GND");
        assert_eq!(blind, sorted(names[0], names[1]), "{target:?}");
        for name in names {
            let planes = trip.back.copper.iter().filter(|c| match c {
                CopperItem::Region { layer, contour, .. } => {
                    let (low, high) = bounds(contour);
                    trip.back.layers[*layer].name == name
                        && close(low, at(1.0, 29.0))
                        && close(high, at(39.0, 1.0))
                }
                _ => false,
            });
            assert_eq!(planes.count(), 1, "{target:?}: {name}");
        }
        for (i, item) in trip.source.copper.iter().enumerate() {
            if let CopperItem::Via { at, protection, .. } = item {
                assert!(!trip.is_lost(&format!("/copper/{i}/protection")));
                let path = format!("/boards/board/vias/copper-{i}/protection");
                let noted = ["filled", "capped", "plugged", "covered"]
                    .iter()
                    .any(|property| trip.is_lost(&format!("{path}/{property}")));
                // Circuit JSON names what it cannot hold. KiCad holds all of it.
                let circuit = target == Target::Circuit;
                assert_eq!(
                    noted,
                    circuit && !protection.is_unknown(),
                    "{target:?}: {i}"
                );
                let kept = trip.back.copper.iter().any(|c| {
                    matches!(c, CopperItem::Via { at: place, protection: back, .. }
                        if close(*place, *at) && back == protection)
                });
                assert!(kept || circuit, "{target:?}: via {i}: {protection:?}");
            }
        }
    }
}

#[test]
fn a_four_layer_board_keeps_its_layers() {
    for target in BOTH {
        let back = named("k10-four-layer-stackup", target).back;
        assert!(near(back.thickness.unwrap(), 1.6), "{target:?}");
        let copper: Vec<_> = back
            .layers
            .iter()
            .filter(|l| matches!(l.kind, LayerKind::Copper | LayerKind::Plane))
            .map(|l| l.name.as_str())
            .filter(|name| four_layers(target).contains(name))
            .collect();
        assert_eq!(copper, four_layers(target), "{target:?}: {:?}", back.layers);
    }
}

#[test]
fn resistors_keep_their_recorded_numbers() {
    for (name, face, turn, pads) in [
        (
            "k10-one-resistor",
            Side::Top,
            0.0,
            [at(24.2, 15.0), at(25.8, 15.0)],
        ),
        (
            "k10-one-bottom-resistor",
            Side::Bottom,
            90.0,
            [at(25.0, 15.8), at(25.0, 14.2)],
        ),
    ] {
        for target in BOTH {
            let back = named(name, target).back;
            let [part] = back.components.as_slice() else {
                panic!("{name} {target:?}: {:?}", back.components)
            };
            assert_eq!(part.designator, "R1");
            assert!(close(part.at, at(25.0, 15.0)), "{name} {target:?}");
            assert!(same_angle(part.rotation_deg, turn, 360.0), "{name}");
            assert_eq!(part.side, face, "{name} {target:?}");
            if target == Target::Kicad {
                assert_eq!(part.comment, "10k", "{name}");
            }
            assert_eq!(back.copper.len(), 2, "{name} {target:?}");
            for (place, pin) in pads.into_iter().zip(["1", "2"]) {
                let found = back.copper.iter().any(|c| {
                    matches!(c, CopperItem::Pad {
                        number, layer, at, shape: PadShape::Rectangle, size_x, size_y,
                        rotation_deg, hole: None, ..
                    } if close(*at, place)
                        && number.as_deref() == Some(pin)
                        && side(&back, *layer) == Some(face)
                        && near(*size_x, 0.9)
                        && near(*size_y, 0.95)
                        && same_angle(*rotation_deg, turn, 180.0))
                });
                assert!(found, "{name} {target:?}: {pin} in {:?}", back.copper);
            }
        }
    }
}

/// The one pad here: its number, shape, sizes, round hole, and plating.
fn drilled(board: &Board, place: Point) -> (Option<&str>, PadShape, [f64; 3], bool) {
    let found: Vec<_> = board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Pad { at, .. } if close(*at, place)))
        .collect();
    let [CopperItem::Pad {
        number,
        shape,
        size_x,
        size_y,
        hole: Some(Hole::Round { diameter }),
        plated,
        ..
    }] = found.as_slice()
    else {
        panic!("{place:?}: {found:?}")
    };
    let sizes = [*size_x, *size_y, *diameter];
    (number.as_deref(), *shape, sizes, *plated)
}

/// The file draws a drilled pad once on each copper layer. One pad with one hole comes back.
#[test]
fn drilled_pads_keep_their_recorded_numbers() {
    let same = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| near(*a, b));
    let back = named("k10-one-thru-hole-pads", Target::Kicad).back;
    assert_eq!(back.copper.len(), 3, "{:?}", back.copper);
    let (number, shape, sizes, plated) = drilled(&back, at(20.0, 15.0));
    assert_eq!((number, shape, plated), (Some("1"), PadShape::Round, true));
    assert!(same(sizes, [1.8, 1.8, 1.0]), "{sizes:?}");
    let (number, shape, sizes, plated) = drilled(&back, at(25.0, 15.0));
    assert_eq!((number, shape, plated), (Some("2"), PadShape::Oval, true));
    assert!(same(sizes, [2.0, 1.4, 0.8]), "{sizes:?}");
    let (number, _, sizes, plated) = drilled(&back, at(30.0, 15.0));
    // The export does not say; KiCad writes an empty number, which its board then states.
    assert_eq!((number, plated), (Some(""), false));
    assert!(same(sizes, [2.0, 2.0, 2.0]), "{sizes:?}");

    let trip = named("k10-one-thru-hole-pads", Target::Circuit);
    assert_eq!(trip.back.copper.len(), 2, "{:?}", trip.back.copper);
    let (number, _, sizes, plated) = drilled(&trip.back, at(20.0, 15.0));
    assert_eq!((number, plated), (Some("1"), true));
    assert!(same(sizes, [1.8, 1.8, 1.0]), "{sizes:?}");
    // An oval pad with a round hole is a rectangle with corners of half its shorter side.
    let (number, shape, sizes, plated) = drilled(&trip.back, at(25.0, 15.0));
    assert_eq!((number, plated), (Some("2"), true));
    assert!(
        matches!(shape, PadShape::RoundedRectangle { radius_ratio } if near(radius_ratio, 0.5)),
        "{shape:?}"
    );
    assert!(same(sizes, [2.0, 1.4, 0.8]), "{sizes:?}");
    // Our reader gives a hole without copper as a cutout.
    let [hole] = trip.back.outline.cutouts.as_slice() else {
        panic!("{:?}", trip.back.outline.cutouts)
    };
    assert!(is_circle(hole, at(30.0, 15.0), 1.0), "{hole:?}");
}

#[test]
fn placed_parts_keep_their_recorded_numbers() {
    let parts = [
        ("U1", (12.0, 15.0), 90.0, Side::Bottom),
        ("U2", (25.0, 15.0), -90.0, Side::Bottom),
        ("U3", (38.0, 15.0), 0.0, Side::Top),
        ("U4", (38.0, 25.0), 90.0, Side::Top),
    ];
    // Pad 1 is 1 by 1, and pad 2 is 1.5 by 0.8.
    let pads = [
        [(11.5, 17.0), (13.5, 14.0)],
        [(25.5, 13.0), (23.5, 16.0)],
        [(36.0, 15.5), (39.0, 13.5)],
        [(38.5, 27.0), (36.5, 24.0)],
    ];
    for name in ["k10-model-placements", "k10-model-placements-library"] {
        for target in BOTH {
            let back = named(name, target).back;
            assert_eq!(back.components.len(), 4, "{name} {target:?}");
            assert_eq!(back.copper.len(), 8, "{name} {target:?}");
            for ((designator, (x, y), turn, face), places) in parts.into_iter().zip(pads) {
                let placed = back.components.iter().any(|c| {
                    c.designator == designator
                        && close(c.at, at(x, y))
                        && same_angle(c.rotation_deg, turn, 360.0)
                        && c.side == face
                });
                assert!(placed, "{name} {target:?}: {designator}");
                let sizes = [("1", 1.0, 1.0), ("2", 1.5, 0.8)];
                for ((x, y), (pin, long, wide)) in places.into_iter().zip(sizes) {
                    let found = back.copper.iter().any(|c| {
                        matches!(c, CopperItem::Pad {
                            number, layer, at: p, size_x, size_y, owner, hole: None, ..
                        } if close(*p, at(x, y))
                            && number.as_deref() == Some(pin)
                            && owner.as_deref() == Some(designator)
                            && side(&back, *layer) == Some(face)
                            && near(*size_x, long)
                            && near(*size_y, wide))
                    });
                    assert!(found, "{name} {target:?}: {designator} pad {pin}");
                }
            }
        }
    }
}

/// A pour from (5, 5) to (45, 25) that stays 0.5 mm away from a 0.8 mm via at (25, 15).
#[test]
fn a_zone_keeps_its_recorded_outline_and_gap() {
    for target in BOTH {
        let back = named("k10-one-zone", target).back;
        let regions: Vec<_> = back
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region {
                    layer,
                    contour,
                    holes,
                    ..
                } => Some((*layer, contour, holes)),
                _ => None,
            })
            .collect();
        let [(layer, contour, holes)] = regions.as_slice() else {
            panic!("{target:?}: {regions:?}")
        };
        assert_eq!(side(&back, *layer), Some(Side::Top), "{target:?}");
        let (low, high) = bounds(contour);
        assert!(
            close(low, at(5.0, 25.0)) && close(high, at(45.0, 5.0)),
            "{target:?}: {low:?} {high:?}"
        );
        let gap = std::iter::once(*contour)
            .chain(holes.iter())
            .flat_map(|c| &c.segments)
            .map(|s| to_segment(at(25.0, 15.0), s))
            .fold(f64::MAX, f64::min);
        assert!(near(gap, 0.9), "{target:?}: {gap}");
        let through = span_of(&back, at(25.0, 15.0), (0.8, 0.4), "SIG");
        assert!(through.is_empty(), "{target:?}");
    }
}

/// The silkscreen strokes of a board, with their widths.
fn ink(board: &Board) -> Vec<(f64, Segment)> {
    let on = |layer: usize| board.layers[layer].kind == LayerKind::Silkscreen;
    let mut strokes = Vec::new();
    for graphic in &board.graphics {
        match graphic {
            Graphic::Line {
                layer,
                from,
                to,
                width,
                ..
            } if on(*layer) => {
                let (from, to) = (*from, *to);
                strokes.push((*width, Segment::Line { from, to }));
            }
            Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } if on(*layer) => {
                let arc = Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                };
                strokes.push((*width, arc));
            }
            Graphic::Path {
                layer,
                contour,
                width,
                ..
            } if on(*layer) => {
                strokes.extend(contour.segments.iter().map(|s| (*width, s.clone())));
            }
            _ => {}
        }
    }
    strokes
}

#[test]
fn silkscreen_keeps_its_recorded_numbers() {
    let trip = named("k10-silkscreen", Target::Kicad);
    let strokes = ink(&trip.back);
    let on_ink = |p: Point, wide: f64| {
        strokes
            .iter()
            .any(|(w, s)| near(*w, wide) && to_segment(p, s) <= TOLERANCE)
    };
    for (x, y, wide) in [
        // The line, and the start, middle, and end of the arc.
        (5.0, 5.0, 0.15),
        (15.0, 5.0, 0.15),
        (20.0, 5.0, 0.2),
        (22.12132, 5.87868, 0.2),
        (23.0, 8.0, 0.2),
        // The circle, and the corners of the triangle.
        (37.0, 8.0, 0.15),
        (35.0, 6.0, 0.15),
        (33.0, 8.0, 0.15),
        (35.0, 10.0, 0.15),
        (5.0, 20.0, 0.15),
        (12.0, 20.0, 0.15),
        (8.5, 26.0, 0.15),
    ] {
        assert!(on_ink(at(x, y), wide), "({x}, {y}) in {strokes:?}");
    }
    // The file has the text HELLO only as pen strokes around (30, 22).
    assert!(trip.source.texts.is_empty() && trip.back.texts.is_empty());
    let letters = strokes.iter().filter(|(w, s)| {
        near(*w, 0.2)
            && matches!(s, Segment::Line { from, .. }
                if (from.x - 130.0).abs() < 5.0 && (from.y + 122.0).abs() < 1.0)
    });
    assert!(letters.count() > 5, "{strokes:?}");
}

/// Our KiCad reader does not read solder paste back, so this looks at the written file: every
/// paste area of the source is a filled shape with the same corners on the same side.
#[test]
fn solder_paste_leaves_as_filled_shapes() {
    for (name, wanted) in [
        ("k10-one-resistor", 2),
        ("k10-one-bottom-resistor", 2),
        ("k10-model-placements", 8),
    ] {
        let source = named(name, Target::Kicad).source;
        let document = board_neutral::convert(&source, &[]).unwrap();
        let written =
            dutchman_board_format_kicad::encode(&document, &Default::default(), false).unwrap();
        let tree = kicad_pcb::sexpr::parse(std::str::from_utf8(&written.bytes).unwrap()).unwrap();
        let on_board = tree.children("gr_poly").map(|s| (s, (0.0, 0.0, 0.0)));
        // The paste of a part is in its footprint, in the footprint's frame.
        let in_parts = tree.children("footprint").flat_map(|part| {
            let at = part.child("at").unwrap();
            let turn = at.num(2).unwrap_or(0.0).to_radians();
            let place = (at.num(0).unwrap(), -at.num(1).unwrap(), turn);
            part.children("fp_poly").map(move |s| (s, place))
        });
        let mut shapes: Vec<(String, Vec<Point>)> = on_board
            .chain(in_parts)
            .filter_map(|(s, (left, up, turn))| {
                let layer = s.child("layer")?.str_at(0)?.to_string();
                let corners = s.child("pts")?.children("xy").filter_map(|p| p.pair());
                let corners = corners
                    .map(|(x, y)| Point {
                        x: left + x * turn.cos() + y * turn.sin(),
                        y: up + x * turn.sin() - y * turn.cos(),
                    })
                    .collect();
                layer.ends_with(".Paste").then_some((layer, corners))
            })
            .collect();
        assert_eq!(shapes.len(), wanted, "{name}: {shapes:?}");
        for graphic in &source.graphics {
            let Graphic::Area { layer, contour, .. } = graphic else {
                continue;
            };
            if source.layers[*layer].kind != LayerKind::Paste {
                continue;
            }
            let on = match side(&source, *layer) {
                Some(Side::Top) => "F.Paste",
                Some(Side::Bottom) => "B.Paste",
                None => panic!("{name}: paste without a side"),
            };
            let found = shapes.iter().position(|(l, corners)| {
                l == on
                    && corners.len() == contour.segments.len()
                    && corners.iter().all(|p| on_edge(*p, contour))
                    && contour.segments.iter().all(|s| {
                        matches!(s, Segment::Line { from, .. }
                            if corners.iter().any(|p| close(*p, *from)))
                    })
            });
            let found = found.unwrap_or_else(|| panic!("{name}: {contour:?} in {shapes:?}"));
            shapes.remove(found);
        }
        assert!(shapes.is_empty(), "{name}: {shapes:?}");
    }
}
