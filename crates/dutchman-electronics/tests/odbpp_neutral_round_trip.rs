//! ODB++ in, KiCad and Circuit JSON out: every ODB++ export of ours goes through the neutral
//! document and each writer, and is read back. The first tests compare each object with the first
//! read; the rest check the numbers that the README.txt of each source board records. Page
//! coordinates (X, Y) of those files are model coordinates (100 + X, -(100 + Y)).
//! `docs/neutral-format/odbpp-end-to-end.md` lists what is kept.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "odbpp", feature = "kicad", feature = "tscircuit"))]
use board_model::{
    Board, Contour, CopperItem, Graphic, Hole, Layer, LayerKind, PadShape, Placement, Point,
    Segment, Side,
};
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

#[path = "support/board_difference.rs"]
mod board_difference;
#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{
    area_and_edge, close, files, near, same_angle, same_contour, Target, Trip,
};

const BOTH: [Target; 2] = [Target::Kicad, Target::Circuit];

/// Every export of ours: a job folder, or a packed job.
const EXPORTS: [&str; 13] = [
    "k10-empty-outline",
    "k10-four-layer-stackup",
    "k10-model-placements",
    "k10-one-bottom-resistor",
    "k10-one-resistor",
    "k10-one-thru-hole-pads",
    "k10-one-track-arc-via",
    "k10-one-zone",
    "k10-outline-shapes",
    "k10-silkscreen",
    "k10-via-fill",
    "k10-via-fill.tgz",
    "k10-via-tenting-spans",
];

fn boards() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../odbpp/tests/boards")
}

/// A job folder as an uncompressed tar file: the form in which the library takes a job, with the
/// same reading as the command.
fn packed(folder: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    for path in files(folder, "") {
        let inside = path.strip_prefix(folder).unwrap();
        let parts: Vec<_> = inside.iter().map(|p| p.to_str().unwrap()).collect();
        let name = parts.join("/");
        let data = std::fs::read(&path).unwrap();
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
        header[148..156].fill(b' ');
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        let sum: usize = header.iter().map(|b| usize::from(*b)).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend(header);
        out.extend(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    out
}

fn trip(name: &str, target: Target) -> Trip {
    let path = boards().join(name);
    let bytes = if path.is_dir() {
        packed(&path)
    } else {
        std::fs::read(&path).unwrap()
    };
    let read = dutchman_electronics::read_odbpp_archive(&bytes)
        .unwrap_or_else(|e| panic!("{name}: read: {e}"))
        .unwrap_or_else(|| panic!("{name}: no job"));
    let mut trip = neutral_round_trip::trip(name, read, target);
    join_drilled_pads(&mut trip);
    trip
}

/// A job lists a drilled pad once on each copper layer, and a hole without copper as a pad of the
/// hole's own size on the first layer. The document has one pad for each hole. This puts that pad
/// in the place of the listed ones, after it has compared them with each other.
fn join_drilled_pads(trip: &mut Trip) {
    let copper: BTreeSet<usize> = (0..trip.source.layers.len())
        .filter(|l| trip.source.layers[*l].kind == LayerKind::Copper)
        .collect();
    let through = trip.source.layers.len();
    let mut pads: Vec<(CopperItem, BTreeSet<usize>)> = Vec::new();
    for i in 0..trip.source.copper.len() {
        let mut whole = trip.source.copper[i].clone();
        let CopperItem::Pad {
            layer,
            at,
            size_x,
            size_y,
            hole: Some(hole),
            plated,
            owner,
            tented,
            mask_expansion,
            ..
        } = &mut whole
        else {
            continue;
        };
        let on = std::mem::replace(layer, through);
        if let (false, Hole::Round { diameter }) = (*plated, *hole) {
            assert!(near(*size_x, diameter) && near(*size_y, diameter));
            trip.source.copper[i] = CopperItem::PolygonPad {
                number: None,
                net: None,
                inner: Vec::new(),
                layer: through,
                at: *at,
                shapes: Vec::new(),
                bottom: None,
                hole: Some(*hole),
                plated: false,
                owner: owner.clone(),
                tented: *tented,
                mask_expansion: *mask_expansion,
            };
            continue;
        }
        // Equal in all but the layer, their copper included.
        if let Some((_, layers)) = pads.iter_mut().find(|(first, _)| *first == whole) {
            assert!(layers.insert(on), "{}: {whole:?}", trip.label);
            let path = format!("/copper/{i}");
            let noted = trip
                .notes
                .iter()
                .any(|n| n.code == "target.intent_flattened" && n.field_paths.contains(&path));
            assert!(noted, "{}: {path}", trip.label);
            trip.joined.insert(i);
        } else {
            trip.source.copper[i] = whole.clone();
            pads.push((whole, BTreeSet::from([on])));
        }
    }
    for (pad, layers) in &pads {
        assert_eq!(*layers, copper, "{}: {pad:?}", trip.label);
    }
    // The layer that stands for all copper.
    trip.source.layers.push(Layer {
        name: "All copper".into(),
        kind: LayerKind::Copper,
        side: None,
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    });
}

/// The name of a check, and the check.
type Check<'a> = (&'a str, fn(&Trip));

/// Runs the checks on every export, and names every one that fails and not only the first.
fn every_export(target: Target, checks: &[Check]) {
    let mut failed = Vec::new();
    for name in EXPORTS {
        let Ok(there_and_back) = catch_unwind(|| trip(name, target)) else {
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
fn every_export_survives_kicad_or_says_what_it_lost() {
    every_export(
        Target::Kicad,
        &[
            ("objects", Trip::check),
            ("drawings", Trip::check_drawings_exactly),
        ],
    );
}

#[test]
fn every_export_survives_circuit_json_or_says_what_it_lost() {
    every_export(Target::Circuit, &[("objects", Trip::check)]);
}

#[test]
fn what_the_shared_checks_leave_out_is_kept_or_named_too() {
    for target in BOTH {
        every_export(target, &[("the rest", board_difference::check_the_rest)]);
    }
}

/// Circuit JSON goes on to KiCad, and KiCad to Circuit JSON and to KiCad a second time.
#[test]
fn what_comes_back_goes_on_without_a_silent_loss() {
    for target in BOTH {
        every_export(
            target,
            &[("the next trip", board_difference::check_the_next_trip)],
        );
    }
}

#[test]
fn every_test_export_is_in_the_list() {
    let found: BTreeSet<String> = std::fs::read_dir(boards())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir() || p.extension().is_none_or(|e| e != "txt"))
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    let listed = BTreeSet::from(EXPORTS.map(str::to_string));
    assert_eq!(found, listed);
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

/// The rectangle from the top left corner of the page to this point.
fn sheet(corner: Point) -> Contour {
    let o = at(0.0, 0.0);
    let corners = [
        o,
        Point {
            x: corner.x,
            y: o.y,
        },
        corner,
        Point {
            x: o.x,
            y: corner.y,
        },
    ];
    let edge = |i: usize| Segment::Line {
        from: corners[i],
        to: corners[(i + 1) % 4],
    };
    Contour {
        segments: (0..4).map(edge).collect(),
    }
}

/// The lowest and the highest corner of the box around the ends of straight pieces.
fn bounds(contour: &Contour) -> (Point, Point) {
    let (mut x, mut y) = (Vec::new(), Vec::new());
    for segment in &contour.segments {
        let Segment::Line { from, to } = segment else {
            panic!("{segment:?}")
        };
        x.extend([from.x, to.x]);
        y.extend([from.y, to.y]);
    }
    let low = |v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min);
    let high = |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max);
    (
        Point {
            x: low(&x),
            y: low(&y),
        },
        Point {
            x: high(&x),
            y: high(&y),
        },
    )
}

#[test]
fn outlines_and_thicknesses_keep_their_recorded_numbers() {
    for target in BOTH {
        for (name, corner, thickness) in [
            ("k10-empty-outline", at(50.0, 30.0), 1.6),
            ("k10-four-layer-stackup", at(50.0, 30.0), 1.6),
            // This export rounds each layer of the stack to 0.01 mm, so they add up to less than
            // the 1.6 mm of the board.
            ("k10-via-fill", at(40.0, 30.0), 1.58),
            ("k10-via-fill.tgz", at(40.0, 30.0), 1.58),
        ] {
            let back = trip(name, target).back;
            let outer = &back.outline.outer;
            assert!(
                same_contour(&sheet(corner), outer),
                "{target:?} {name}: {outer:?}"
            );
            assert!(near(back.thickness.unwrap(), thickness), "{target:?}");
        }
    }
}

#[test]
fn a_rounded_corner_and_cutouts_keep_their_recorded_numbers() {
    for target in BOTH {
        let outline = trip("k10-outline-shapes", target).back.outline;
        // 50 by 30 mm without the corner outside a radius of 4 mm.
        let (area, edge) = area_and_edge(&outline.outer);
        assert!(
            (area - 1496.566).abs() <= edge * 0.001,
            "{target:?}: {area}"
        );
        assert_eq!(outline.cutouts.len(), 3, "{target:?}");
        let round = outline.cutouts.iter().any(|c| {
            c.segments.iter().all(|s| {
                matches!(s, Segment::Arc { center, radius, .. }
                    if close(*center, at(10.0, 15.0)) && near(*radius, 1.5))
            })
        });
        assert!(round, "{target:?}: {:?}", outline.cutouts);
        let straight: Vec<&Contour> = outline
            .cutouts
            .iter()
            .filter(|c| c.segments.iter().all(|s| matches!(s, Segment::Line { .. })))
            .collect();
        // The rectangle from (20, 10) to (28, 14), and the triangle.
        for (low, high, area) in [
            (at(20.0, 14.0), at(28.0, 10.0), 32.0),
            (at(35.0, 26.0), at(42.0, 20.0), 21.0),
        ] {
            let found = straight.iter().any(|c| {
                let (a, b) = bounds(c);
                close(a, low) && close(b, high) && near(area_and_edge(c).0, area)
            });
            assert!(found, "{target:?}: {area} in {straight:?}");
        }
    }
}

/// The one via at this place: diameter, drill, net, tenting, and the sorted names of the layers it
/// joins, with no names for a through via.
type ViaNumbers = (f64, f64, Option<String>, [Option<bool>; 2], Vec<String>);

fn via_at(board: &Board, place: Point) -> ViaNumbers {
    let mut found = board.copper.iter().filter_map(|c| match c {
        CopperItem::Via {
            at,
            diameter,
            drill,
            net,
            tented,
            layers,
            ..
        } if close(*at, place) => {
            let mut names: Vec<String> = layers
                .map(|(a, z)| [a, z].map(|l| board.layers[l].name.clone()).to_vec())
                .unwrap_or_default();
            names.sort();
            Some((*diameter, *drill, net.clone(), *tented, names))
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
fn tracks_arcs_and_vias_keep_their_recorded_numbers() {
    for target in BOTH {
        let back = trip("k10-one-track-arc-via", target).back;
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
        let (diameter, drill, net, _, span) = via_at(&back, at(40.0, 20.0));
        assert!(near(diameter, 0.8) && near(drill, 0.4), "{target:?}");
        assert_eq!((net.as_deref(), span.len()), (Some("GND"), 0), "{target:?}");
    }
    // A quarter circle of radius 5 from (30, 10) to (35, 15), kept as an arc by KiCad.
    let back = trip("k10-one-track-arc-via", Target::Kicad).back;
    let arc = back.copper.iter().any(|c| {
        matches!(c, CopperItem::TrackArc { center, radius, start_deg, end_deg, width, net, .. }
            if close(*center, at(30.0, 15.0))
                && near(*radius, 5.0)
                && near(*width, 0.3)
                && same_angle(*start_deg, 0.0, 360.0)
                && same_angle(*end_deg, 90.0, 360.0)
                && net.as_deref() == Some("SIG"))
    });
    assert!(arc, "{:?}", back.copper);
}

#[test]
fn vias_keep_their_recorded_span_and_tenting() {
    for target in BOTH {
        let layers = match target {
            Target::Kicad => ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"],
            Target::Circuit => ["top", "inner1", "inner2", "bottom"],
        };
        let names = |span: &[usize]| -> Vec<String> {
            let mut names: Vec<_> = span.iter().map(|l| layers[*l].to_string()).collect();
            names.sort();
            names
        };
        const SPANS: &str = "k10-via-tenting-spans";
        const FILL: &str = "k10-via-fill";
        let recorded: [(&str, Point, &[usize]); 8] = [
            (SPANS, at(5.0, 15.0), &[]),
            (SPANS, at(30.0, 15.0), &[0, 1]),
            (SPANS, at(35.0, 15.0), &[1, 2]),
            (FILL, at(10.0, 10.0), &[]),
            (FILL, at(20.0, 10.0), &[]),
            (FILL, at(30.0, 10.0), &[]),
            (FILL, at(10.0, 20.0), &[]),
            (FILL, at(20.0, 20.0), &[0, 1]),
        ];
        for (name, place, span) in recorded {
            let (across, bore, wanted) = if name == SPANS {
                (0.8, 0.4, "SIG")
            } else {
                (0.6, 0.3, "GND")
            };
            let (diameter, drill, net, _, joined) = via_at(&trip(name, target).back, place);
            assert!(
                near(diameter, across) && near(drill, bore),
                "{target:?} {place:?}: {diameter} {drill}"
            );
            assert_eq!(net.as_deref(), Some(wanted), "{target:?} {place:?}");
            assert_eq!(joined, names(span), "{target:?} {place:?}");
        }
    }
    // Covered on the top and on the bottom.
    let back = trip("k10-via-tenting-spans", Target::Kicad).back;
    for (x, covered) in [
        (5.0, [true, true]),
        (10.0, [true, true]),
        (15.0, [false, false]),
        (20.0, [true, false]),
        (25.0, [false, true]),
    ] {
        let (_, _, _, tented, _) = via_at(&back, at(x, 15.0));
        assert_eq!(tented, covered.map(Some), "{x}");
    }
}

/// Four of the five vias of k10-via-fill are filled, capped, or plugged, which KiCad holds and
/// Circuit JSON names.
#[test]
fn each_protected_via_is_kept_or_named() {
    for target in BOTH {
        for name in ["k10-via-fill", "k10-via-fill.tgz"] {
            let trip = trip(name, target);
            let mut named = Vec::new();
            for (i, item) in trip.source.copper.iter().enumerate() {
                let CopperItem::Via { at, protection, .. } = item else {
                    continue;
                };
                assert!(!trip.is_lost(&format!("/copper/{i}/protection")));
                let path = format!("/boards/board/vias/copper-{i}/protection");
                let named_here = ["filled", "capped", "plugged", "covered"]
                    .iter()
                    .any(|property| trip.is_lost(&format!("{path}/{property}")));
                if target == Target::Circuit {
                    assert_eq!(named_here, !protection.is_unknown(), "{}", trip.label);
                } else {
                    assert!(!named_here, "{}: {at:?}", trip.label);
                    let kept = trip.back.copper.iter().any(|c| {
                        matches!(c, CopperItem::Via { at: place, protection: back, .. }
                            if close(*place, *at) && back == protection)
                    });
                    assert!(kept, "{}: {at:?} {protection:?}", trip.label);
                }
                if !protection.is_unknown() {
                    named.push(*at);
                }
            }
            assert_eq!(named.len(), 4, "{}: {named:?}", trip.label);
            // The via at (10, 10) is plain.
            assert!(!named.iter().any(|p| close(*p, at(10.0, 10.0))));
        }
    }
}

/// Whether a rectangular surface pad of this size, turned by this angle, is here on this side.
fn surface_pad(board: &Board, place: Point, size: (f64, f64), turn: f64, face: Side) -> bool {
    board.copper.iter().any(|c| {
        matches!(c, CopperItem::Pad {
            layer, at, shape: PadShape::Rectangle, size_x, size_y, rotation_deg, hole: None, ..
        } if close(*at, place)
            && side(board, *layer) == Some(face)
            && near(*size_x, size.0)
            && near(*size_y, size.1)
            && same_angle(*rotation_deg, turn, 180.0))
    })
}

#[test]
fn resistors_keep_their_recorded_numbers() {
    let top = [at(24.2, 15.0), at(25.8, 15.0)];
    let bottom = [at(25.0, 15.8), at(25.0, 14.2)];
    for (name, face, turn, pads) in [
        ("k10-one-resistor", Side::Top, 0.0, top),
        ("k10-one-bottom-resistor", Side::Bottom, 90.0, bottom),
    ] {
        for target in BOTH {
            let back = trip(name, target).back;
            let [part] = back.components.as_slice() else {
                panic!("{name} {target:?}: {:?}", back.components)
            };
            assert_eq!(part.designator, "R1");
            assert!(close(part.at, at(25.0, 15.0)), "{name} {target:?}");
            assert!(same_angle(part.rotation_deg, turn, 360.0), "{name}");
            assert_eq!(part.side, face, "{name} {target:?}");
            if target == Target::Kicad {
                // The export joins the library and the footprint name with an underscore.
                assert_eq!((&*part.comment, &*part.footprint), ("10k", "test_R_0603"));
            }
            assert_eq!(back.copper.len(), 2, "{name} {target:?}");
            for (place, pin) in pads.into_iter().zip(["1", "2"]) {
                assert!(
                    surface_pad(&back, place, (0.9, 0.95), turn, face),
                    "{name} {target:?}: {pin} in {:?}",
                    back.copper
                );
                let numbered = back.copper.iter().any(|c| {
                    matches!(c, CopperItem::Pad { at, .. } if close(*at, place))
                        && c.pad_number() == Some(pin)
                });
                assert!(numbered, "{name} {target:?}: {pin}");
            }
        }
    }
}

#[test]
fn parts_on_both_sides_keep_their_recorded_places() {
    let parts = [
        ("U1", at(12.0, 15.0), 90.0, Side::Bottom),
        ("U2", at(25.0, 15.0), -90.0, Side::Bottom),
        ("U3", at(38.0, 15.0), 0.0, Side::Top),
        ("U4", at(38.0, 25.0), 90.0, Side::Top),
    ];
    // Of each part, the 1 mm square pad and the pad of 1.5 by 0.8 mm.
    let pads = [
        (at(11.5, 17.0), at(13.5, 14.0)),
        (at(25.5, 13.0), at(23.5, 16.0)),
        (at(36.0, 15.5), at(39.0, 13.5)),
        (at(38.5, 27.0), at(36.5, 24.0)),
    ];
    for target in BOTH {
        let back = trip("k10-model-placements", target).back;
        let mut found: Vec<&Placement> = back.components.iter().collect();
        found.sort_by(|a, b| a.designator.cmp(&b.designator));
        assert_eq!(found.len(), parts.len(), "{target:?}: {found:?}");
        for ((part, (name, place, turn, face)), (square, long)) in found.iter().zip(parts).zip(pads)
        {
            assert_eq!(part.designator, name, "{target:?}");
            assert!(close(part.at, place), "{target:?} {part:?}");
            assert!(same_angle(part.rotation_deg, turn, 360.0), "{part:?}");
            assert_eq!(part.side, face, "{target:?} {name}");
            for (place, size) in [(square, (1.0, 1.0)), (long, (1.5, 0.8))] {
                assert!(
                    surface_pad(&back, place, size, turn, face),
                    "{target:?} {name}: {place:?} in {:?}",
                    back.copper
                );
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

#[test]
fn drilled_pads_and_holes_keep_their_recorded_numbers() {
    let same = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| near(*a, b));
    let name = "k10-one-thru-hole-pads";
    // The job has five pads for the three holes.
    let there_and_back = trip(name, Target::Kicad);
    assert_eq!(there_and_back.source.copper.len(), 5);
    assert_eq!(there_and_back.joined.len(), 2);
    let back = there_and_back.back;
    assert_eq!(back.copper.len(), 3);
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

    let trip = trip(name, Target::Circuit);
    let (number, _, sizes, plated) = drilled(&trip.back, at(20.0, 15.0));
    assert_eq!((number, plated), (Some("1"), true));
    assert!(same(sizes, [1.8, 1.8, 1.0]), "{sizes:?}");
    // Our reader gives an unplated hole as a cutout.
    let [cutout] = trip.back.outline.cutouts.as_slice() else {
        panic!("{:?}", trip.back.outline.cutouts)
    };
    for segment in &cutout.segments {
        assert!(
            matches!(segment, Segment::Arc { center, radius, .. }
                if close(*center, at(30.0, 15.0)) && near(*radius, 1.0)),
            "{segment:?}"
        );
    }
    // An oval pad with a round hole is a rectangle with corners of half its shorter side.
    let (number, shape, sizes, plated) = drilled(&trip.back, at(25.0, 15.0));
    assert_eq!((number, plated), (Some("2"), true));
    assert!(
        matches!(shape, PadShape::RoundedRectangle { radius_ratio } if near(radius_ratio, 0.5)),
        "{shape:?}"
    );
    assert!(same(sizes, [2.0, 1.4, 0.8]), "{sizes:?}");
}

/// The filled copper of a board, with its layer.
fn regions(board: &Board) -> Vec<(usize, &Contour)> {
    let items = board.copper.iter();
    items
        .filter_map(|c| match c {
            CopperItem::Region { layer, contour, .. } => Some((*layer, contour)),
            _ => None,
        })
        .collect()
}

#[test]
fn zones_and_planes_keep_their_recorded_size() {
    for target in BOTH {
        let back = trip("k10-one-zone", target).back;
        let found = regions(&back);
        let [(layer, contour)] = found.as_slice() else {
            panic!("{target:?}: {found:?}")
        };
        assert_eq!(side(&back, *layer), Some(Side::Top), "{target:?}");
        let (low, high) = bounds(contour);
        assert!(
            close(low, at(5.0, 25.0)) && close(high, at(45.0, 5.0)),
            "{target:?}: {low:?} {high:?}"
        );
        // 40 by 20 mm without a gap of radius 0.9 around the via. The gap is drawn as straight
        // lines, and KiCad rounds the corners a little.
        let (area, _) = area_and_edge(contour);
        assert!((area - 797.46).abs() < 0.1, "{target:?}: {area}");

        for name in ["k10-via-fill", "k10-via-fill.tgz"] {
            // A plane on each of the four layers, 1 mm in from the edge.
            let back = trip(name, target).back;
            let found = regions(&back);
            let layers: BTreeSet<usize> = found.iter().map(|(layer, _)| *layer).collect();
            assert_eq!((found.len(), layers.len()), (4, 4), "{target:?} {name}");
            for (_, contour) in found {
                let (low, high) = bounds(contour);
                assert!(
                    close(low, at(1.0, 29.0)) && close(high, at(39.0, 1.0)),
                    "{target:?} {name}: {low:?} {high:?}"
                );
            }
        }
    }
}

#[test]
fn silkscreen_keeps_its_recorded_numbers() {
    let trip = trip("k10-silkscreen", Target::Kicad);
    // The job holds the word HELLO as strokes, and so does the board we write.
    assert!(trip.source.texts.is_empty() && trip.back.texts.is_empty());
    let back = &trip.back;
    for graphic in &back.graphics {
        let (Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Area { layer, .. }
        | Graphic::Path { layer, .. }) = graphic;
        assert_eq!(side(back, *layer), Some(Side::Top), "{graphic:?}");
    }
    let line = |a: Point, z: Point| {
        back.graphics.iter().any(|g| {
            matches!(g, Graphic::Line { from, to, width, .. }
                if ((close(*from, a) && close(*to, z)) || (close(*from, z) && close(*to, a)))
                    && near(*width, 0.15))
        })
    };
    assert!(line(at(5.0, 5.0), at(15.0, 5.0)));
    let triangle = [at(5.0, 20.0), at(12.0, 20.0), at(8.5, 26.0)];
    for (i, corner) in triangle.iter().enumerate() {
        assert!(line(*corner, triangle[(i + 1) % 3]), "{corner:?}");
    }
    // A quarter circle, and a whole one.
    for (center, r, wide, whole) in [
        (at(20.0, 8.0), 3.0, 0.2, 90.0),
        (at(35.0, 8.0), 2.0, 0.15, 360.0),
    ] {
        let turns = back.graphics.iter().filter_map(|g| match g {
            Graphic::Arc {
                center: c,
                radius,
                width,
                start_deg,
                end_deg,
                ..
            } if close(*c, center) && near(*radius, r) && near(*width, wide) => {
                // From 0 to 360 is a whole circle, not none.
                let turn = (end_deg - start_deg).rem_euclid(360.0);
                Some(if turn == 0.0 { 360.0 } else { turn })
            }
            _ => None,
        });
        let turn: f64 = turns.sum();
        assert!(near(turn, whole), "{center:?}: {turn}");
    }
}
