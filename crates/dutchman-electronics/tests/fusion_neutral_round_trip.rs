//! Fusion Electronics in, KiCad and Circuit JSON out: every Fusion board of our own goes through
//! the neutral document and each writer, and is read back. The boards that come back are then
//! converted again: Circuit JSON to KiCad, KiCad to Circuit JSON, and KiCad to KiCad.
//!
//! The first tests compare each object with the read before it, and each loss needs a note. Then
//! every board at the end of a way is measured against its `expected.json`. Fusion shrank the
//! library parts of these boards when it saved them (`docs/eagle/fusion.md`), and it saved one
//! copper layer thicker than designed, so three numbers are not those of `expected.json`; each
//! says so where it stands. `docs/neutral-format/fusion-end-to-end.md` lists what is kept.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "eagle", feature = "kicad", feature = "tscircuit"))]
use board_model::{Board, Contour, CopperItem, Hole, InputFormat, Point, Segment, Side};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{area_and_edge, close, near, same_angle, Target, Trip};
#[path = "support/board_difference.rs"]
mod board_difference;
use board_difference::{extent, unexplained, written_a_second_time};

/// The saved pads are 0.015 to 0.13 mm across, so they need a finer comparison.
const PAD_TOLERANCE: f64 = 0.00001;

/// Fusion saved every length of the library as the scripted number times this. The evidence is in
/// `docs/eagle/fusion.md`; no `expected.json` has it.
const SAVED_SCALE: f64 = 0.0254;

/// Boards with four copper layers. Their files save 0.035 mm for copper layer 15 and not the
/// designed 0.0175 mm (`docs/eagle/fusion.md`), so they are 1.5225 mm thick and not 1.505 mm.
const FOUR_LAYERS: [&str; 6] = [
    "f08-4layer",
    "f09-blind-buried",
    "f10-custom-part",
    "f11-schematic",
    "f12-design-rules",
    "f13-via-rings",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../eagle-brd/tests/boards/fusion")
}

/// Every Fusion board of ours, by name.
fn boards() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("expected.json").is_file())
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn trip(name: &str, target: Target) -> Trip {
    let path = root().join(name).join(format!("{name}.brd"));
    let read = eagle_brd::Eagle
        .read(&std::fs::read(path).unwrap())
        .unwrap_or_else(|e| panic!("{name}: read: {e}"));
    neutral_round_trip::trip(name, read, target)
}

/// Runs a check on every board, and names every board that fails and not only the first.
fn every_board(check: fn(&str)) {
    let failed: Vec<String> = boards()
        .into_iter()
        .filter(|name| catch_unwind(AssertUnwindSafe(|| check(name))).is_err())
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn every_board_has_its_numbers_beside_it() {
    let found = neutral_round_trip::files(&root(), ".brd");
    assert_eq!(found.len(), 12, "{found:?}");
    assert_eq!(boards().len(), 12);
}

#[test]
fn every_board_survives_kicad_or_says_what_it_lost() {
    every_board(|name| {
        let there = trip(name, Target::Kicad);
        there.check();
        there.check_drawings_exactly();
        measured(name, &there.back);
    });
}

#[test]
fn every_board_survives_circuit_json_or_says_what_it_lost() {
    every_board(|name| {
        let there = trip(name, Target::Circuit);
        there.check();
        measured(name, &there.back);
    });
}

/// The part fields, stack sheets, zones, and rules, which the shared checks leave out.
#[test]
fn what_the_shared_checks_leave_out_is_kept_or_named_too() {
    every_board(|name| {
        for target in [Target::Kicad, Target::Circuit] {
            let there = trip(name, target);
            let found = unexplained(
                &there.source,
                &there.reread().board,
                &there.notes,
                &[
                    "part fields",
                    "stack sheets",
                    "via rings",
                    "zones",
                    "zone clearances",
                    "zone widths",
                    "design rules",
                    "classes",
                    "dimensions",
                    "locks",
                    "groups",
                    "keepouts",
                ],
            );
            assert!(found.is_empty(), "{}: {found:#?}", there.label);
        }
    });
}

#[test]
fn every_board_goes_on_from_circuit_json_to_kicad() {
    every_board(|name| {
        let there = trip(name, Target::Circuit).onward(Target::Kicad);
        there.check();
        measured(name, &there.back);
    });
}

#[test]
fn every_board_goes_on_from_kicad_to_circuit_json() {
    every_board(|name| {
        let there = trip(name, Target::Kicad).onward(Target::Circuit);
        there.check();
        measured(name, &there.back);
    });
}

#[test]
fn a_kicad_board_written_a_second_time_says_the_same() {
    every_board(|name| {
        let second = written_a_second_time(&trip(name, Target::Kicad));
        measured(name, &second.back);
    });
}

#[test]
fn a_board_from_circuit_json_says_the_same_when_kicad_writes_it_again() {
    every_board(|name| {
        let first = trip(name, Target::Circuit).onward(Target::Kicad);
        let second = written_a_second_time(&first);
        measured(name, &second.back);
    });
}

fn number(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap()
}

fn list<'a>(v: &'a Value, pointer: &str) -> &'a [Value] {
    v.pointer(pointer).unwrap().as_array().unwrap()
}

fn numbers(v: &Value, pointer: &str) -> Vec<f64> {
    let mut found: Vec<f64> = list(v, pointer)
        .iter()
        .map(|n| n.as_f64().unwrap())
        .collect();
    found.sort_by(f64::total_cmp);
    found
}

/// Checks that a board has the numbers of its `expected.json`, whichever way it came.
fn measured(name: &str, board: &Board) {
    let path = root().join(name).join("expected.json");
    let expected: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    outline_and_holes(name, board, &expected);
    parts_and_pads(name, board, &expected);
    vias(name, board, &expected);
    tracks(name, board, &expected);
    pours(name, board, &expected);
    let on: BTreeSet<&str> = board.copper.iter().filter_map(CopperItem::net).collect();
    let named = list(&expected, "/nets/names").iter();
    let named: BTreeSet<&str> = named.map(|n| n.as_str().unwrap()).collect();
    assert_eq!(on, named, "{name}: nets");
}

/// The center and the diameter of a contour that is one circle.
fn circle(contour: &Contour) -> Option<(Point, f64)> {
    let mut found: Option<(Point, f64)> = None;
    for s in &contour.segments {
        let Segment::Arc { center, radius, .. } = *s else {
            return None;
        };
        if found.is_some_and(|(c, d)| !close(c, center) || !near(d, 2.0 * radius)) {
            return None;
        }
        found = Some((center, 2.0 * radius));
    }
    found
}

/// The outline, the round cutouts, and the holes without copper. Circuit JSON has the outline as
/// chords within 0.0001 mm, so its box and its area stand for the corner arc, which the shared
/// checks compare point by point. A finished board shows a hole of Circuit JSON as a cutout.
fn outline_and_holes(name: &str, board: &Board, expected: &Value) {
    let thickness = if FOUR_LAYERS.contains(&name) {
        1.5225
    } else {
        number(&expected["stack"], "total_thickness_mm")
    };
    assert!(near(board.thickness.unwrap(), thickness), "{name}");

    let want = &expected["board"];
    let size = [0.0, 0.0, number(want, "width"), number(want, "height")];
    let found = extent(&board.outline.outer);
    assert!(
        found.iter().zip(size).all(|(a, b)| near(*a, b)),
        "{name}: {found:?}"
    );
    let cutouts = list(want, "/cutouts");
    let mut holes: Vec<(Point, f64)> = board
        .outline
        .cutouts
        .iter()
        .map(|c| circle(c).unwrap_or_else(|| panic!("{name}: {c:?}")))
        .collect();
    let mut area = area_and_edge(&board.outline.outer).0;
    for cutout in cutouts {
        let center = Point {
            x: number(cutout, "cx"),
            y: number(cutout, "cy"),
        };
        let diameter = number(cutout, "diameter");
        let place = holes
            .iter()
            .position(|(c, d)| close(*c, center) && near(*d, diameter));
        let (_, diameter) = holes.swap_remove(place.unwrap_or_else(|| panic!("{name}: {cutout}")));
        area -= std::f64::consts::PI * diameter * diameter / 4.0;
    }
    assert!(near(area, number(want, "area_mm2")), "{name}: {area}");

    let mut drills: Vec<f64> = holes.iter().map(|(_, d)| *d).collect();
    for item in &board.copper {
        if let CopperItem::Pad {
            hole: Some(hole),
            plated: false,
            ..
        }
        | CopperItem::PolygonPad {
            hole: Some(hole),
            plated: false,
            ..
        } = item
        {
            drills.push(hole.round_diameter().unwrap());
        }
    }
    drills.sort_by(f64::total_cmp);
    let want = numbers(expected, "/holes/unplated/diameters");
    assert_eq!(drills.len(), want.len(), "{name}: {drills:?}");
    assert!(
        drills.iter().zip(&want).all(|(a, b)| near(*a, *b)),
        "{name}: {drills:?}"
    );
}

/// The pads of each package as `lib/fixtures.scr` scripts them: x, y, width, height, and drill.
/// A long pad is twice as long as it is wide.
fn package(name: &str) -> &'static [(f64, f64, f64, f64, Option<f64>)] {
    match name {
        "R0603" => &[
            (-0.825, 0.0, 0.8, 0.95, None),
            (0.825, 0.0, 0.8, 0.95, None),
        ],
        "TH2" => &[
            (0.0, 0.0, 1.6, 1.6, Some(0.9)),
            (5.08, 0.0, 4.8, 2.4, Some(0.9)),
        ],
        "FIXT3" => &[
            (-0.95, -1.0, 0.6, 1.0, None),
            (0.95, -1.0, 0.6, 1.0, None),
            (0.0, 1.0, 0.6, 1.0, None),
        ],
        other => panic!("package {other} has no scripted pads here"),
    }
}

struct Pad {
    at: Point,
    /// Along the X and Y axes of the board.
    size: (f64, f64),
    drill: Option<f64>,
    owner: String,
    side: Option<Side>,
}

/// The pads with copper on a face of the board. A through pad whose rings differ from layer to
/// layer comes back from Circuit JSON with a pad of its own on each inner layer, which the shared
/// checks compare.
fn pads(board: &Board) -> Vec<Pad> {
    let mut found = Vec::new();
    for item in &board.copper {
        let CopperItem::Pad {
            layer,
            at,
            size_x,
            size_y,
            rotation_deg,
            hole,
            plated,
            owner,
            ..
        } = item
        else {
            continue;
        };
        let on = &board.layers[*layer];
        let inner = on.side.is_none() && on.position.is_some();
        if inner || (hole.is_some() && !plated) {
            continue;
        }
        let (sin, cos) = rotation_deg.to_radians().sin_cos();
        let (sin, cos) = (sin.abs(), cos.abs());
        found.push(Pad {
            at: *at,
            size: (cos * size_x + sin * size_y, sin * size_x + cos * size_y),
            drill: hole.map(|h| match h {
                Hole::Round { diameter } => diameter,
                other => panic!("{other:?}"),
            }),
            owner: owner.clone().unwrap_or_default(),
            side: on.side,
        });
    }
    found
}

fn parts_and_pads(name: &str, board: &Board, expected: &Value) {
    let parts = list(expected, "/parts/list");
    assert_eq!(board.components.len(), parts.len(), "{name}: parts");
    let pads = pads(board);
    let mut wanted = 0;
    let mut plated = 0;
    for part in parts {
        let designator = part["ref"].as_str().unwrap();
        let place = Point {
            x: number(part, "x"),
            y: number(part, "y"),
        };
        let turn = number(part, "rot");
        let side = if part["side"] == "top" {
            Side::Top
        } else {
            Side::Bottom
        };
        let found = board.components.iter().find(|c| c.designator == designator);
        let found = found.unwrap_or_else(|| panic!("{name}: no {designator}"));
        assert!(
            close(found.at, place)
                && same_angle(found.rotation_deg, turn, 360.0)
                && found.side == side
                && part["value"] == found.comment.as_str()
                && part["package"] == found.footprint.as_str(),
            "{name}: {found:?}"
        );
        let (sin, cos) = turn.to_radians().sin_cos();
        for (x, y, width, height, drill) in package(part["package"].as_str().unwrap()) {
            let (x, y) = (x * SAVED_SCALE, y * SAVED_SCALE);
            // The reader turns a bottom part over the X axis, and then to its place.
            let y = if side == Side::Bottom { -y } else { y };
            let at = Point {
                x: place.x + cos * x - sin * y,
                y: place.y + sin * x + cos * y,
            };
            let (s, c) = (sin.abs(), cos.abs());
            let size = (
                (c * width + s * height) * SAVED_SCALE,
                (s * width + c * height) * SAVED_SCALE,
            );
            let near = |a: f64, b: f64| (a - b).abs() <= PAD_TOLERANCE;
            let same = pads.iter().filter(|p| {
                near(p.at.x, at.x)
                    && near(p.at.y, at.y)
                    && near(p.size.0, size.0)
                    && near(p.size.1, size.1)
                    && p.owner == designator
                    && match (p.drill, drill) {
                        (Some(a), Some(b)) => near(a, b * SAVED_SCALE),
                        (None, None) => p.side == Some(side),
                        _ => false,
                    }
            });
            assert_eq!(same.count(), 1, "{name}: {designator} pad at {at:?}");
            wanted += 1;
            plated += u64::from(drill.is_some());
        }
    }
    assert_eq!(pads.len(), wanted, "{name}: pads");
    let count = expected["holes"]["plated_pad_drills"]["count"].as_u64();
    assert_eq!(Some(plated), count, "{name}: plated drills");
}

/// Each via with its place, drill, ring, and layers. A via of `f13-via-rings` without a saved ring
/// has the one that Fusion's own Gerber files draw, and we draw the ring that is smaller than its
/// hole as wide as the hole: that number is our choice, not a measured one.
fn vias(name: &str, board: &Board, expected: &Value) {
    let wanted = list(expected, "/vias/list");
    let count = |c: &&CopperItem| matches!(c, CopperItem::Via { .. });
    assert_eq!(
        board.copper.iter().filter(count).count(),
        wanted.len(),
        "{name}: vias"
    );
    for via in wanted {
        let place = Point {
            x: number(via, "x"),
            y: number(via, "y"),
        };
        let bore = number(via, "drill");
        let ring = via["diameter"]
            .as_f64()
            .unwrap_or_else(|| number(&via["ring_diameter_in_fusion_gerbers"], "Top"))
            .max(bore);
        // The top layer is the first copper layer, and the next one the second.
        let blind = via.get("span_ordinal").map(|ends| {
            assert_eq!(*ends, serde_json::json!([1, 2]), "{name}");
            BTreeSet::from(["copper 0".to_string(), "copper 1".to_string()])
        });
        let same = board.copper.iter().filter(|c| {
            let CopperItem::Via {
                net,
                at,
                diameter,
                drill,
                layers,
                ..
            } = c
            else {
                return false;
            };
            let span = layers.map(|(a, z)| {
                BTreeSet::from([a, z].map(|l| board_difference::layer_name(board, l)))
            });
            close(*at, place)
                && near(*drill, bore)
                && near(*diameter, ring)
                && net.as_deref() == via["net"].as_str()
                && span == blind
        });
        assert_eq!(same.count(), 1, "{name}: {via}");
    }
}

/// The length of the tracks on each face, and every width. An arc may come back as chords within
/// 0.0001 mm.
fn tracks(name: &str, board: &Board, expected: &Value) {
    let mut lengths: BTreeMap<&str, f64> = BTreeMap::new();
    let widths = numbers(expected, "/tracks/width_classes");
    let mut used = BTreeSet::new();
    for item in &board.copper {
        let (layer, length, width) = match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => (*layer, (to.x - from.x).hypot(to.y - from.y), *width),
            CopperItem::TrackArc {
                layer,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => {
                let sweep = (end_deg - start_deg).rem_euclid(360.0);
                (*layer, radius * sweep.to_radians(), *width)
            }
            _ => continue,
        };
        assert_eq!(item.net(), Some("SIG"), "{name}");
        let side = match board.layers[layer].side {
            Some(Side::Top) => "Top",
            Some(Side::Bottom) => "Bottom",
            None => panic!("{name}: a track on an inner layer"),
        };
        *lengths.entry(side).or_default() += length;
        let class = widths.iter().position(|w| near(*w, width));
        used.insert(class.unwrap_or_else(|| panic!("{name}: width {width}")));
    }
    assert_eq!(used.len(), widths.len(), "{name}: widths");
    let wanted = expected["tracks"]["length_by_layer"].as_object().unwrap();
    assert_eq!(lengths.len(), wanted.len(), "{name}: {lengths:?}");
    for (layer, length) in wanted {
        let length = length.as_f64().unwrap();
        assert!(near(lengths[layer.as_str()], length), "{name}: {lengths:?}");
    }
}

/// The box around the copper of each pour is the designed outline. The files hold no poured
/// copper: the areas within that box are our own fill.
fn pours(name: &str, board: &Board, expected: &Value) {
    let areas: Vec<(&Contour, usize, Option<&str>)> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region { layer, contour, .. } => Some((contour, *layer, c.net())),
            _ => None,
        })
        .collect();
    let wanted = list(expected, "/polygons/list");
    assert_eq!(areas.is_empty(), wanted.is_empty(), "{name}: pours");
    for pour in wanted {
        assert_eq!(pour["layer"], "Top", "{name}");
        let mut found = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for (contour, layer, net) in &areas {
            assert_eq!(*net, pour["net"].as_str(), "{name}");
            assert_eq!(board.layers[*layer].side, Some(Side::Top), "{name}");
            let own = extent(contour);
            for i in 0..2 {
                found[i] = found[i].min(own[i]);
                found[i + 2] = found[i + 2].max(own[i + 2]);
            }
        }
        let corner = |i: usize| list(pour, "/outline").iter().map(move |c| c[i].as_f64());
        for i in 0..2 {
            let least = corner(i).map(Option::unwrap).fold(f64::MAX, f64::min);
            let most = corner(i).map(Option::unwrap).fold(f64::MIN, f64::max);
            assert!(
                near(found[i], least) && near(found[i + 2], most),
                "{name}: {found:?}"
            );
        }
    }
}
