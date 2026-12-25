//! Gerber sets in, KiCad and Circuit JSON out: every Gerber test set of ours that has an outline
//! goes through the neutral document and each writer, and is read back. The first tests compare
//! each object with the first read; the rest check numbers that the sets' README.txt and drill
//! files record. `docs/neutral-format/gerber-end-to-end.md` lists what is kept.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "gerber", feature = "kicad", feature = "tscircuit"))]
use board_model::{Board, Contour, CopperItem, Hole, Placement, Point, Segment, Side};
use gerber::{read_set, SetFile};
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

#[path = "support/board_difference.rs"]
mod board_difference;
#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{close, files, near, same_angle, same_contour, Target, Trip};

const BOTH: [Target; 2] = [Target::Kicad, Target::Circuit];

/// A set of ours: its folder, the file it is read from, and a folder whose drill files replace
/// its own.
#[derive(Clone, Copy)]
struct Set {
    folder: &'static str,
    entry: &'static str,
    drills: Option<&'static str>,
}

const fn set(folder: &'static str, entry: &'static str, drills: Option<&'static str>) -> Set {
    Set {
        folder,
        entry,
        drills,
    }
}

const ALTIUM: Set = set(
    "altium-all-features",
    "all-features_Copper_Signal_Top.gbr",
    None,
);
const ALL_FEATURES: Set = set("kicad-all-features", "k10-all-features-job.gbrjob", None);
const PLAIN: Set = set(
    "kicad-all-features-plain",
    "k10-all-features-F_Cu.gtl",
    None,
);
const PLAIN_SEPARATE: Set = set(
    "kicad-all-features-plain",
    "k10-all-features-F_Cu.gtl",
    Some("kicad-all-features-separate-drills"),
);
const SLOTS: Set = set("kicad-oval-drills", "k10-oval-drills-job.gbrjob", None);
const ROUTED_SLOTS: Set = set(
    "kicad-oval-drills",
    "k10-oval-drills-job.gbrjob",
    Some("kicad-oval-drills/route"),
);
const VIA_FILL: Set = set("k10-via-fill", "k10-via-fill-job.gbrjob", None);

const SETS: [Set; 7] = [
    ALTIUM,
    ALL_FEATURES,
    PLAIN,
    PLAIN_SEPARATE,
    SLOTS,
    ROUTED_SLOTS,
    VIA_FILL,
];

fn boards() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../gerber/tests/boards")
}

/// The files of a folder, by name.
fn folder(name: &str) -> Vec<SetFile> {
    let mut files: Vec<SetFile> = std::fs::read_dir(boards().join(name))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| SetFile {
            name: p.file_name().unwrap().to_string_lossy().into_owned(),
            bytes: std::fs::read(&p).unwrap(),
        })
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

fn trip(set: Set, target: Target) -> Trip {
    let label = format!("{} with drills {:?}", set.folder, set.drills);
    let mut files = folder(set.folder);
    if let Some(drills) = set.drills {
        files.retain(|f| !f.name.ends_with(".drl"));
        let others = folder(drills).into_iter();
        files.extend(others.filter(|f| f.name.ends_with(".drl")));
    }
    let read = read_set(set.entry, &files).unwrap_or_else(|e| panic!("{label}: read: {e}"));
    neutral_round_trip::trip(&label, read, target)
}

/// The name of a check, and the check.
type Check<'a> = (&'a str, fn(&Trip));

/// Runs the checks on every set, and names every set that fails and not only the first.
fn every_set(target: Target, checks: &[Check]) {
    let mut failed = Vec::new();
    for set in SETS {
        let name = format!("{} with drills {:?}", set.folder, set.drills);
        let Ok(there_and_back) = catch_unwind(|| trip(set, target)) else {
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
fn every_set_survives_kicad_or_says_what_it_lost() {
    every_set(
        Target::Kicad,
        &[
            ("objects", Trip::check),
            ("drawings", Trip::check_drawings_exactly),
        ],
    );
}

#[test]
fn every_set_survives_circuit_json_or_says_what_it_lost() {
    every_set(Target::Circuit, &[("objects", Trip::check)]);
}

#[test]
fn what_the_shared_checks_leave_out_is_kept_or_named_too() {
    for target in BOTH {
        every_set(target, &[("the rest", board_difference::check_the_rest)]);
    }
}

/// Circuit JSON goes on to KiCad, and KiCad to Circuit JSON and to KiCad a second time.
#[test]
fn what_comes_back_goes_on_without_a_silent_loss() {
    for target in BOTH {
        every_set(
            target,
            &[("the next trip", board_difference::check_the_next_trip)],
        );
    }
}

#[test]
fn every_test_set_is_in_the_list() {
    let folder = |readme: &PathBuf| readme.parent()?.file_name()?.to_str().map(str::to_string);
    let found: BTreeSet<String> = files(&boards(), "README.txt")
        .iter()
        .map(|readme| folder(readme).unwrap())
        .collect();
    // The separate drill files have no outline; they are read with the plain set's layers.
    let listed: BTreeSet<String> = SETS
        .iter()
        .flat_map(|s| [Some(s.folder), s.drills])
        .flatten()
        .filter(|name| !name.contains('/'))
        .map(str::to_string)
        .collect();
    assert_eq!(found, listed);
}

#[test]
fn a_set_draws_its_copper_and_names_no_tracks_or_texts() {
    for set in SETS {
        let source = trip(set, Target::Kicad).source;
        assert!(source.texts.is_empty() && source.variants.is_empty());
        for item in &source.copper {
            assert!(
                matches!(
                    item,
                    CopperItem::Region { .. }
                        | CopperItem::Via { .. }
                        | CopperItem::PolygonPad { .. }
                ),
                "{}: {item:?}",
                set.folder
            );
        }
    }
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// The rectangle between two corners.
fn rectangle(a: Point, b: Point) -> Contour {
    let corners = [a, at(b.x, a.y), b, at(a.x, b.y)];
    let edge = |i: usize| Segment::Line {
        from: corners[i],
        to: corners[(i + 1) % 4],
    };
    Contour {
        segments: (0..4).map(edge).collect(),
    }
}

/// The lowest and the highest corner of the box around the pieces' ends.
fn bounds(contour: &Contour) -> (Point, Point) {
    let (mut low, mut high) = (at(f64::MAX, f64::MAX), at(f64::MIN, f64::MIN));
    for segment in &contour.segments {
        let Segment::Line { from, to } = segment else {
            panic!("{segment:?}")
        };
        for p in [from, to] {
            low = at(low.x.min(p.x), low.y.min(p.y));
            high = at(high.x.max(p.x), high.y.max(p.y));
        }
    }
    (low, high)
}

/// The rectangle from `a`, its upper left corner, to `b`, with corners of this radius.
fn rounded(a: Point, b: Point, radius: f64) -> Contour {
    let (left, right) = (a.x + radius, b.x - radius);
    let (top, bottom) = (a.y - radius, b.y + radius);
    let line = |from, to| Segment::Line { from, to };
    let arc = |x, y, start_deg| Segment::Arc {
        center: at(x, y),
        radius,
        start_deg,
        end_deg: start_deg - 90.0,
        clockwise: true,
    };
    Contour {
        segments: vec![
            line(at(left, a.y), at(right, a.y)),
            arc(right, top, 90.0),
            line(at(b.x, top), at(b.x, bottom)),
            arc(right, bottom, 0.0),
            line(at(right, b.y), at(left, b.y)),
            arc(left, bottom, 270.0),
            line(at(a.x, bottom), at(a.x, top)),
            arc(left, top, 180.0),
        ],
    }
}

/// k10-all-features.README.txt: 100 x 70 with corners of radius 3. The other boards have none.
#[test]
fn outlines_keep_their_recorded_size() {
    for target in BOTH {
        for (set, corner, radius) in [
            (ALL_FEATURES, at(200.0, -170.0), Some(3.0)),
            (PLAIN, at(200.0, -170.0), Some(3.0)),
            (SLOTS, at(150.0, -130.0), None),
            (VIA_FILL, at(140.0, -130.0), None),
        ] {
            let back = trip(set, target).back;
            let start = at(100.0, -100.0);
            let wanted = match radius {
                Some(radius) => rounded(start, corner, radius),
                None => rectangle(start, corner),
            };
            assert!(
                same_contour(&wanted, &back.outline.outer),
                "{target:?} {}: {:?}",
                set.folder,
                back.outline.outer
            );
            // The plain set has no job file, so its 1.6 mm is the reader's own assumption.
            assert!(near(back.thickness.unwrap(), 1.6), "{target:?}");
        }
    }
}

#[test]
fn the_round_cutout_of_the_altium_set_keeps_its_place() {
    // Center (46.5, 5.5) and radius 1.5, drawn as short lines.
    for target in BOTH {
        let back = trip(ALTIUM, target).back;
        let [cutout] = back.outline.cutouts.as_slice() else {
            panic!("{target:?}: {:?}", back.outline.cutouts)
        };
        let (low, high) = bounds(cutout);
        assert!(
            close(low, at(45.0, 4.0)) && close(high, at(48.0, 7.0)),
            "{target:?}: {low:?} {high:?}"
        );
    }
}

#[test]
fn component_layers_place_the_recorded_parts() {
    let parts = [
        ("J1", "Pin", "PIN", at(115.0, -128.0), 0.0, Side::Top),
        ("R1", "R_0603", "10k", at(115.0, -158.0), 0.0, Side::Top),
        ("R2", "R_0603", "1k", at(135.0, -158.0), 90.0, Side::Bottom),
        ("R3", "R_0603", "4k7", at(170.0, -164.0), 0.0, Side::Top),
        ("U1", "Shapes", "SHAPES", at(130.0, -108.0), 0.0, Side::Top),
        ("U3", "Zone", "ZONE", at(180.0, -150.0), 0.0, Side::Top),
        ("U4", "Stack", "STACK", at(155.0, -164.0), 0.0, Side::Top),
    ];
    for target in BOTH {
        let back = trip(ALL_FEATURES, target).back;
        let mut found: Vec<&Placement> = back.components.iter().collect();
        found.sort_by(|a, b| a.designator.cmp(&b.designator));
        assert_eq!(found.len(), parts.len(), "{target:?}: {found:?}");
        for (part, (name, footprint, value, place, turn, side)) in found.iter().zip(parts) {
            assert_eq!(part.designator, name, "{target:?}");
            assert!(close(part.at, place), "{target:?} {part:?}");
            assert!(same_angle(part.rotation_deg, turn, 360.0), "{part:?}");
            assert_eq!(part.side, side, "{target:?} {name}");
            if target == Target::Kicad {
                assert_eq!((&*part.footprint, &*part.comment), (footprint, value));
            }
        }
    }
}

/// The diameter of the one via at this place, its drill, and the names of the layers it joins;
/// no names for a through via.
fn via_at(board: &Board, place: Point) -> (f64, f64, Vec<String>) {
    let mut found = board.copper.iter().filter_map(|c| match c {
        CopperItem::Via {
            at,
            diameter,
            drill,
            layers,
            ..
        } if close(*at, place) => {
            let mut names: Vec<String> = layers
                .map(|(a, z)| [a, z].map(|l| board.layers[l].name.clone()).to_vec())
                .unwrap_or_default();
            names.sort();
            Some((*diameter, *drill, names))
        }
        _ => None,
    });
    let via = found
        .next()
        .unwrap_or_else(|| panic!("no via at {place:?}"));
    assert!(found.next().is_none(), "{place:?}");
    via
}

#[test]
fn vias_keep_their_drill_and_span() {
    for target in BOTH {
        let names = |span: &[usize]| -> Vec<String> {
            let layers = match target {
                Target::Kicad => ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"],
                Target::Circuit => ["top", "inner1", "inner2", "bottom"],
            };
            let mut names: Vec<_> = span.iter().map(|l| layers[*l].to_string()).collect();
            names.sort();
            names
        };
        let recorded: [(Set, Point, f64, f64, &[usize]); 8] = [
            (ALL_FEATURES, at(120.0, -150.0), 0.4, 0.8, &[0, 1]),
            (ALL_FEATURES, at(130.0, -150.0), 0.2, 0.5, &[0, 1]),
            (ALL_FEATURES, at(125.0, -150.0), 0.4, 0.8, &[1, 2]),
            (VIA_FILL, at(110.0, -110.0), 0.3, 0.6, &[]),
            (VIA_FILL, at(120.0, -110.0), 0.3, 0.6, &[]),
            (VIA_FILL, at(130.0, -110.0), 0.3, 0.6, &[]),
            (VIA_FILL, at(110.0, -120.0), 0.3, 0.6, &[]),
            (VIA_FILL, at(120.0, -120.0), 0.3, 0.6, &[0, 1]),
        ];
        for (set, place, size, ring, span) in recorded {
            // The drill file gives the hole; the flashes on every layer it joins give the ring.
            let (diameter, drill, joined) = via_at(&trip(set, target).back, place);
            assert!(
                near(diameter, ring) && near(drill, size),
                "{target:?} {place:?}: {diameter} {drill}"
            );
            assert_eq!(joined, names(span), "{target:?} {place:?}");
        }
    }
}

/// Where the hole comes back that no copper surrounds: a KiCad pad, or a cutout.
fn unplated(back: &Board, place: Point, length: f64, width: f64) -> bool {
    let pad = back.copper.iter().any(|c| match c {
        CopperItem::Pad {
            at,
            plated: false,
            hole: Some(Hole::Round { diameter }),
            ..
        } => close(*at, place) && near(*diameter, length) && near(*diameter, width),
        CopperItem::Pad {
            at,
            plated: false,
            hole:
                Some(Hole::Slot {
                    width: w,
                    length: l,
                    rotation_deg,
                }),
            rotation_deg: turn,
            ..
        } => {
            close(*at, place)
                && near(*l, length)
                && near(*w, width)
                && same_angle(turn + rotation_deg, 0.0, 180.0)
        }
        _ => false,
    });
    let (x, r) = ((length - width) / 2.0, width / 2.0);
    let line = |s: f64| Segment::Line {
        from: at(place.x - s * x, place.y - s * r),
        to: at(place.x + s * x, place.y - s * r),
    };
    let end = |s: f64, start_deg: f64| Segment::Arc {
        center: at(place.x + s * x, place.y),
        radius: r,
        start_deg,
        end_deg: start_deg + 180.0,
        clockwise: false,
    };
    let slot = Contour {
        segments: vec![line(1.0), end(1.0, -90.0), line(-1.0), end(-1.0, 90.0)],
    };
    pad || back.outline.cutouts.iter().any(|c| same_contour(&slot, c))
}

#[test]
fn unplated_holes_and_slots_come_back() {
    for target in BOTH {
        let back = trip(ALL_FEATURES, target).back;
        for place in [at(148.0, -108.0), at(180.0, -150.0)] {
            assert!(unplated(&back, place, 1.0, 1.0), "{target:?} {place:?}");
        }
        // From (140.3, -110) to (141.7, -110), 1 mm wide, as one hit and as a route.
        for set in [SLOTS, ROUTED_SLOTS] {
            let back = trip(set, target).back;
            assert!(unplated(&back, at(141.0, -110.0), 2.4, 1.0), "{target:?}");
        }
    }
}

/// The plated holes that no pad of the set surrounds. KiCad and Circuit JSON each get one as a
/// pad of the hole's own size. Those with flashed lands are through-hole pads or vias, so none
/// is left that a writer must name as lost.
#[test]
fn each_plated_hole_without_a_pad_is_kept_or_named() {
    for target in BOTH {
        for (set, kicad, circuit) in [
            // 51 vias, and eight round holes, two slots, and a square one with lands.
            (ALTIUM, 0, 0),
            (ALL_FEATURES, 0, 0),
            // The three slots set off from their pads' copper.
            (SLOTS, 0, 0),
            (VIA_FILL, 0, 0),
        ] {
            let wanted = match target {
                Target::Kicad => kicad,
                Target::Circuit => circuit,
            };
            let trip = trip(set, target);
            let holes = trip.source.copper.iter().enumerate().filter(|(_, c)| {
                matches!(c, CopperItem::PolygonPad { shapes, hole: Some(_), plated: true, .. }
                    if shapes.is_empty())
            });
            let named = holes.filter(|(i, c)| trip.is_lost(&trip.pad_path(*i, c)));
            assert_eq!(named.count(), wanted, "{}", trip.label);
        }
    }
}

#[test]
fn planes_keep_their_distance_from_the_edge() {
    // A GND plane on each of the four layers of k10-via-fill, 1 mm in from the edge.
    for target in BOTH {
        let back = trip(VIA_FILL, target).back;
        let mut layers = BTreeSet::new();
        for item in &back.copper {
            let CopperItem::Region {
                layer,
                contour,
                net,
                ..
            } = item
            else {
                continue;
            };
            let straight = |s: &Segment| matches!(s, Segment::Line { .. });
            if !contour.segments.iter().all(straight) {
                continue;
            }
            let (low, high) = bounds(contour);
            assert!(
                close(low, at(101.0, -129.0)) && close(high, at(139.0, -101.0)),
                "{target:?}: {low:?} {high:?}"
            );
            // Our KiCad reader does not read the net of a filled shape.
            if target == Target::Circuit {
                assert_eq!(net.as_deref(), Some("GND"));
            }
            layers.insert(*layer);
        }
        assert_eq!(layers.len(), 4, "{target:?}");
    }
}
