//! KiCad in, KiCad and Circuit JSON out: every KiCad 10 board of our own goes through the neutral
//! document and each writer, and is read back. The first tests compare each object with the first
//! read; the rest check numbers that the boards' README.txt records. Page coordinates (X, Y) of
//! those files are model coordinates (100 + X, -(100 + Y)).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "kicad", feature = "tscircuit"))]
use board_model::{
    Board, Contour, CopperItem, Graphic, Hole, InputFormat, PadShape, Point, Segment, Side,
};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

#[path = "support/board_difference.rs"]
mod board_difference;
#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{area_and_edge, close, files, near, same_angle, Target, Trip};

const BOTH: [Target; 2] = [Target::Kicad, Target::Circuit];

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Every committed KiCad 10 test board of our own, by path.
fn kicad_boards() -> Vec<PathBuf> {
    let mut boards = files(&crates(), ".kicad_pcb");
    boards.retain(|p| p.file_name().unwrap().to_string_lossy().starts_with("k10-"));
    assert!(!boards.is_empty());
    boards
}

/// One of our KiCad boards, by its name without the extension.
fn kicad_named(name: &str, target: Target) -> Trip {
    let path = format!("kicad-pcb/tests/boards/{name}.kicad_pcb");
    trip(&crates().join(path), target)
}

fn trip(path: &Path, target: Target) -> Trip {
    let label = path.display().to_string();
    let read = kicad_pcb::KiCad
        .read(&std::fs::read(path).unwrap())
        .unwrap_or_else(|e| panic!("{label}: read: {e}"));
    neutral_round_trip::trip(&label, read, target)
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

/// Runs the checks on every board, and names every board that fails and not only the first.
fn every_board(target: Target, checks: &[Check]) {
    let mut failed = Vec::new();
    for path in kicad_boards() {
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

/// A copper area with more points than we write in one shape comes back as pieces, which are
/// judged as their union.
#[test]
fn a_large_copper_area_survives_kicad_in_pieces() {
    let path = crates().join("kicad-pcb/tests/boards/k10-four-layer.kicad_pcb");
    let text = std::fs::read_to_string(path).unwrap();
    let teeth: String = (0..1500)
        .rev()
        .map(|i| {
            let x = 200.0 + f64::from(i) * 0.04;
            format!(" (xy {x:.2} {})", if i % 2 == 0 { 120 } else { 121 })
        })
        .collect();
    let large = format!(
        "{}(gr_poly (pts (xy 200 100) (xy 259.96 100){teeth}) (stroke (width 0) (type default)) \
         (fill yes) (layer \"F.Cu\")))\n",
        text.trim_end().strip_suffix(')').unwrap()
    );
    let read = kicad_pcb::KiCad.read(large.as_bytes()).unwrap();
    let there = neutral_round_trip::trip("large area", read, Target::Kicad);
    assert!(there
        .notes
        .iter()
        .any(|n| n.message.contains("pieces that share their edges")));
    there.check();
}

#[test]
fn every_board_survives_circuit_json_or_says_what_it_lost() {
    every_board(Target::Circuit, &[("objects", Trip::check)]);
}

fn vias(board: &Board, place: Point) -> Vec<&CopperItem> {
    let here = |c: &&CopperItem| matches!(c, CopperItem::Via { at, .. } if close(*at, place));
    board.copper.iter().filter(here).collect()
}

/// The names of the layers that the one via at this place joins; none for a through via.
fn span_of(board: &Board, place: Point, size: (f64, f64), named: Option<&str>) -> Vec<String> {
    let found = vias(board, place);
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
    assert_eq!(net.as_deref(), named, "{place:?}");
    let mut names: Vec<String> = layers
        .map(|(a, z)| [a, z].map(|l| board.layers[l].name.clone()).to_vec())
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn tracks_arcs_and_vias_keep_their_recorded_numbers() {
    for target in BOTH {
        let back = kicad_named("k10-one-track-arc-via", target).back;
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
        let through = span_of(&back, at(40.0, 20.0), (0.8, 0.4), Some("GND"));
        assert!(through.is_empty(), "{target:?}: {through:?}");
    }
    // A quarter circle of radius 5 from (30, 10) to (35, 15), kept as an arc by KiCad.
    let back = kicad_named("k10-one-track-arc-via", Target::Kicad).back;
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
fn blind_and_buried_vias_keep_their_recorded_layers() {
    for (target, names) in [
        (Target::Kicad, ["F.Cu", "In1.Cu", "In2.Cu"]),
        (Target::Circuit, ["top", "inner1", "inner2"]),
    ] {
        let sorted = |a: &str, b: &str| {
            let mut pair = vec![a.to_string(), b.to_string()];
            pair.sort();
            pair
        };
        let [front, first, second] = names;
        let back = kicad_named("k10-via-tenting-spans", target).back;
        for (x, layers) in [
            (5.0, Vec::new()),
            (30.0, sorted(front, first)),
            (35.0, sorted(first, second)),
        ] {
            let got = span_of(&back, at(x, 15.0), (0.8, 0.4), Some("SIG"));
            assert_eq!(got, layers, "{target:?} {x}");
        }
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
            let back = kicad_named(name, target).back;
            let [part] = back.components.as_slice() else {
                panic!("{name} {target:?}: {:?}", back.components)
            };
            assert_eq!(part.designator, "R1");
            assert!(close(part.at, at(25.0, 15.0)), "{name} {target:?}");
            assert!(same_angle(part.rotation_deg, turn, 360.0), "{name}");
            assert_eq!(part.side, face, "{name} {target:?}");
            if target == Target::Kicad {
                assert_eq!(
                    (part.comment.as_str(), part.footprint.as_str()),
                    ("10k", "R_0603")
                );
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

/// The pad here: its number, shape, sizes, round hole, and plating.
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

/// k10-one-resistor with the number of its first pad taken away. README.txt puts the two pads at
/// X 24.2 and 25.8, Y 15.
#[test]
fn an_empty_pad_number_stays_empty_in_both_targets() {
    let path = crates().join("kicad-pcb/tests/boards/k10-one-resistor.kicad_pcb");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(text.matches("(pad \"1\" smd").count(), 1);
    let text = text.replace("(pad \"1\" smd", "(pad \"\" smd");
    for target in BOTH {
        let read = kicad_pcb::KiCad.read(text.as_bytes()).unwrap();
        let trip = neutral_round_trip::trip("empty number", read, target);
        for board in [&trip.source, &trip.back] {
            for (place, wanted) in [(at(24.2, 15.0), ""), (at(25.8, 15.0), "2")] {
                let found: Vec<_> = board
                    .copper
                    .iter()
                    .filter(|c| matches!(c, CopperItem::Pad { at, .. } if close(*at, place)))
                    .collect();
                assert_eq!(found.len(), 1, "{target:?} {place:?}");
                assert_eq!(found[0].pad_number(), Some(wanted), "{target:?}");
            }
        }
        assert!(
            !trip
                .notes
                .iter()
                .any(|n| n.field_paths.iter().any(|p| p.ends_with("/number"))),
            "{target:?}: {:?}",
            trip.notes
        );
    }
}

#[test]
fn drilled_pads_keep_their_recorded_numbers() {
    let same = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| near(*a, b));
    let back = kicad_named("k10-one-thru-hole-pads", Target::Kicad).back;
    let (number, shape, sizes, plated) = drilled(&back, at(20.0, 15.0));
    assert_eq!((number, shape, plated), (Some("1"), PadShape::Round, true));
    assert!(same(sizes, [1.8, 1.8, 1.0]), "{sizes:?}");
    let (number, shape, sizes, plated) = drilled(&back, at(25.0, 15.0));
    assert_eq!((number, shape, plated), (Some("2"), PadShape::Oval, true));
    assert!(same(sizes, [2.0, 1.4, 0.8]), "{sizes:?}");
    let (number, _, sizes, plated) = drilled(&back, at(30.0, 15.0));
    assert_eq!((number, plated), (Some(""), false));
    assert!(same(sizes, [2.0, 2.0, 2.0]), "{sizes:?}");

    let trip = kicad_named("k10-one-thru-hole-pads", Target::Circuit);
    let (number, _, sizes, plated) = drilled(&trip.back, at(20.0, 15.0));
    assert_eq!((number, plated), (Some("1"), true));
    assert!(same(sizes, [1.8, 1.8, 1.0]), "{sizes:?}");
    // The bare hole comes back as a cutout, 2 across.
    let [cutout] = trip.back.outline.cutouts.as_slice() else {
        panic!("{:?}", trip.back.outline.cutouts)
    };
    let (width, height) = extent(cutout);
    assert!(near(width, 2.0) && near(height, 2.0), "{width} {height}");
    // An oval pad with a round hole is a rectangle with corners of half its shorter side.
    let (number, shape, sizes, plated) = drilled(&trip.back, at(25.0, 15.0));
    assert_eq!((number, plated), (Some("2"), true));
    assert!(
        matches!(shape, PadShape::RoundedRectangle { radius_ratio } if near(radius_ratio, 0.5)),
        "{shape:?}"
    );
    assert!(same(sizes, [2.0, 1.4, 0.8]), "{sizes:?}");
}

/// The front, inner, and back sizes that k10-padstack.README.txt gives its plain pads.
#[test]
fn pad_stacks_keep_their_recorded_inner_copper() {
    let trip = kicad_named("k10-padstack", Target::Kicad);
    for (place, front, inner, behind) in [
        (at(10.0, 12.0), (2.0, 2.0), (1.2, 1.2), (3.0, 1.5)),
        (at(20.0, 12.0), (2.0, 2.0), (2.0, 2.0), (3.0, 1.6)),
        (at(30.0, 12.0), (1.8, 1.8), (1.8, 1.8), (2.4, 1.6)),
        // On the bottom, so the rectangle is on the front of the board.
        (at(25.0, 22.0), (3.0, 1.5), (2.0, 2.0), (2.0, 2.0)),
    ] {
        let pad = trip.back.copper.iter().find_map(|c| match c {
            CopperItem::Pad {
                at,
                size_x,
                size_y,
                bottom,
                inner,
                ..
            } if close(*at, place) => Some(((*size_x, *size_y), *bottom, inner)),
            _ => None,
        });
        let (size, bottom, layers) = pad.unwrap_or_else(|| panic!("{place:?}"));
        assert!(near(size.0, front.0) && near(size.1, front.1), "{size:?}");
        let (_, x, y) = bottom.unwrap_or_else(|| panic!("{place:?}"));
        assert!(near(x, behind.0) && near(y, behind.1), "{x} {y}");
        assert_eq!(layers.len(), 2, "{place:?}");
        for (_, contours) in layers {
            let [contour] = contours.as_slice() else {
                panic!("{place:?}: {contours:?}")
            };
            let (width, height) = extent(contour);
            assert!(
                near(width, inner.0) && near(height, inner.1),
                "{place:?}: {width} by {height}"
            );
        }
    }
    // The back of pad 4 is a trapezoid, and no named shape: it is drawn in the padstack.
    let turned = at(40.0, 12.0);
    let index = trip
        .source
        .copper
        .iter()
        .position(|c| matches!(c, CopperItem::PolygonPad { at, .. } if close(*at, turned)));
    let parts = &trip.source.components;
    let part = parts.iter().position(|c| c.designator == "U1").unwrap();
    let pad = index.unwrap();
    let path = format!("/boards/board/footprints/footprint-{part}/pads/pad-{pad}");
    assert!(!trip.is_lost(&path), "{path}");
    assert!(trip.back.copper.iter().any(|c| matches!(c,
        CopperItem::PolygonPad { at, bottom: Some(_), hole: Some(_), .. } if close(*at, turned))));
}

/// The width and height of an upright contour.
fn extent(contour: &Contour) -> (f64, f64) {
    let (mut x, mut y) = (Vec::new(), Vec::new());
    for s in &contour.segments {
        match s {
            Segment::Line { from, to } => {
                x.extend([from.x, to.x]);
                y.extend([from.y, to.y]);
            }
            Segment::Arc { center, radius, .. } => {
                x.extend([center.x - radius, center.x + radius]);
                y.extend([center.y - radius, center.y + radius]);
            }
        }
    }
    let width = |v: &[f64]| {
        v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min)
    };
    (width(&x), width(&y))
}

#[test]
fn texts_and_drawings_keep_their_recorded_numbers() {
    let back = kicad_named("k10-silkscreen", Target::Kicad).back;
    let texts: Vec<_> = back.texts.iter().filter(|t| t.content == "HELLO").collect();
    let [text] = texts.as_slice() else {
        panic!("{texts:?}")
    };
    assert!(close(text.at, at(30.0, 22.0)) && near(text.height, 1.5));
    assert_eq!(side(&back, text.layer), Some(Side::Top));
    let line = back.graphics.iter().any(|g| {
        matches!(g, Graphic::Line { from, to, width, .. }
            if close(*from, at(5.0, 5.0)) && close(*to, at(15.0, 5.0)) && near(*width, 0.15))
    });
    assert!(line, "{:?}", back.graphics);
    // A quarter circle, and a circle that comes back in two halves.
    for (center, r) in [(at(20.0, 8.0), 3.0), (at(35.0, 8.0), 2.0)] {
        let arc = back.graphics.iter().any(|g| {
            matches!(g, Graphic::Arc { center: c, radius, .. }
                if close(*c, center) && near(*radius, r))
        });
        assert!(arc, "{center:?}");
    }

    // all-features fills a circle of radius 2 on the silkscreen.
    let back = kicad_named("k10-all-features", Target::Kicad).back;
    let disc = back.graphics.iter().any(|g| match g {
        Graphic::Area { contour, .. } => matches!(contour.segments.as_slice(),
            [Segment::Arc { center, radius, .. }]
                if close(*center, at(65.0, 48.0)) && near(*radius, 2.0)),
        _ => false,
    });
    assert!(disc, "{:?}", back.graphics);
}

/// The area of each filled copper shape on the front, and the length of its edges.
fn front_areas(board: &Board) -> Vec<(f64, f64)> {
    board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } if side(board, *layer) == Some(Side::Top) => {
                let own = area_and_edge(contour);
                Some(
                    holes
                        .iter()
                        .map(area_and_edge)
                        .fold(own, |(a, e), (h, more)| (a - h, e + more)),
                )
            }
            _ => None,
        })
        .collect()
}

#[test]
fn zones_keep_their_recorded_areas() {
    // The filled areas of all-features, as KiCad gives them: the zone on GND, and U3's own.
    for target in BOTH {
        let trip = kicad_named("k10-all-features", target);
        let found = front_areas(&trip.back);
        for want in [793.948, 78.2093] {
            assert!(
                found
                    .iter()
                    .any(|(area, edge)| (area - want).abs() <= edge * 0.001),
                "{target:?}: {want} in {found:?}"
            );
        }
    }
}

#[test]
fn a_zone_leaves_as_a_zone_with_its_fill_and_net() {
    let source = kicad_named("k10-one-zone", Target::Kicad).source;
    let document = board_neutral::convert(&source, &[]).unwrap();
    let written =
        dutchman_board_format_kicad::encode(&document, &Default::default(), false).unwrap();
    let tree = kicad_pcb::sexpr::parse(std::str::from_utf8(&written.bytes).unwrap()).unwrap();
    // The source states the zone, so the fill is not written a second time as a shape.
    let zones: Vec<_> = tree
        .children("zone")
        .map(|s| ["layer", "net"].map(|key| s.child(key).and_then(|c| c.str_at(0))))
        .collect();
    assert_eq!(zones, [[Some("F.Cu"), Some("GND")]]);
    assert_eq!(tree.children("gr_poly").count(), 0);

    for target in BOTH {
        let back = kicad_named("k10-one-zone", target).back;
        let regions: Vec<_> = back
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region { contour, .. } => Some(extent(contour)),
                _ => None,
            })
            .collect();
        // Outline (5, 5) to (45, 25).
        let [(width, height)] = regions.as_slice() else {
            panic!("{target:?}: {regions:?}")
        };
        assert!(
            near(*width, 40.0) && near(*height, 20.0),
            "{target:?}: {regions:?}"
        );
        if matches!(target, Target::Kicad) {
            assert!(back.copper.iter().any(|c| matches!(
                c,
                CopperItem::Region { net, .. } if net.as_deref() == Some("GND")
            )));
        }
        let through = span_of(&back, at(25.0, 15.0), (0.8, 0.4), Some("SIG"));
        assert!(through.is_empty(), "{target:?}");
    }
}

/// Every part of k10-text-upright is named "L1". A document names one part by a designator.
#[test]
fn only_the_first_part_keeps_a_repeated_designator() {
    let trip = kicad_named("k10-text-upright", Target::Kicad);
    assert_eq!(trip.source.components.len(), 15);
    for (i, part) in trip.source.components.iter().enumerate() {
        assert_eq!(part.designator, "L1");
        let noted = trip.is_lost(&format!("/components/{i}/designator"));
        assert_eq!(noted, i > 0, "{i}");
    }
    let mut kept: Vec<_> = trip
        .back
        .components
        .iter()
        .map(|c| c.designator.as_str())
        .collect();
    kept.sort_unstable();
    let mut want = [""; 15];
    want[14] = "L1";
    assert_eq!(kept, want);
}

/// A pad says which part it is on by designator, so with a repeated one the note says that the
/// first part got it.
#[test]
fn a_pad_of_a_repeated_designator_has_a_note() {
    let mut source = kicad_named("k10-one-resistor", Target::Kicad).source;
    let document = board_neutral::convert(&source, &[]).unwrap();
    let noted = |document: &dutchman_board_model::Document| {
        let mut paths = document.notes.iter().flat_map(|n| &n.field_paths);
        paths.any(|p| p == "/copper/0/owner")
    };
    assert!(!noted(&document));
    source.components.push(source.components[0].clone());
    let document = board_neutral::convert(&source, &[]).unwrap();
    assert!(noted(&document));
    let parts = &document.boards["board"].components;
    assert_eq!(parts["component-0"].designator, "R1");
    assert_eq!(parts["component-1"].designator, "");
}

/// Pad 1 of k10-padstack is 2.0 mm round on the front and 3.0 by 1.5 mm on the back. The
/// comparison of a joined pad with its source catches a back that is 0.1 mm narrower.
#[test]
fn a_joined_pad_with_other_copper_is_caught() {
    let mut there = kicad_named("k10-padstack", Target::Circuit);
    there.check();
    let narrowed = there.back.copper.iter_mut().find_map(|item| match item {
        CopperItem::Pad {
            bottom: Some((_, width, _)),
            ..
        } if (*width - 3.0).abs() < TOLERANCE => Some(width),
        _ => None,
    });
    *narrowed.expect("the joined pad 1") -= 0.1;
    let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| there.check()));
    assert!(checked.is_err());
}
