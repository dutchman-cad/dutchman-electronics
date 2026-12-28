//! Altium in, KiCad and Circuit JSON out: every committed Altium board goes through the neutral
//! document and each writer, and is read back. The first tests compare each object with the
//! first read; the rest check numbers that the boards' README.txt records.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "altium", feature = "kicad", feature = "tscircuit"))]
use board_model::{Board, CopperItem, Hole, InputFormat, PadShape, Point, Segment, Side};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{area_and_edge, close, files, near, same_angle, Target, Trip, TOLERANCE};
#[path = "support/board_difference.rs"]
mod board_difference;

const BOTH: [Target; 2] = [Target::Kicad, Target::Circuit];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards")
}

/// Every committed Altium test board, by path.
fn boards() -> Vec<PathBuf> {
    files(&root(), ".PcbDoc")
}

fn named(name: &str, target: Target) -> Trip {
    trip(&root().join(name), target)
}

fn trip(path: &Path, target: Target) -> Trip {
    let label = path.display().to_string();
    let read = altium_pcbdoc::Altium
        .read(&std::fs::read(path).unwrap())
        .unwrap_or_else(|e| panic!("{label}: read: {e}"));
    neutral_round_trip::trip(&label, read, target)
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// The side of the layer a copper item lies on, on the board that was read back.
fn side(board: &Board, layer: usize) -> Option<Side> {
    board.layers[layer].side
}

/// Whether the board has one track with these ends, in either direction.
fn has_track(trip: &Trip, a: Point, b: Point, wide: f64, on: Side, named: Option<&str>) -> bool {
    trip.back
        .copper
        .iter()
        .filter(|c| match c {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } => {
                ((close(*from, a) && close(*to, b)) || (close(*from, b) && close(*to, a)))
                    && near(*width, wide)
                    && side(&trip.back, *layer) == Some(on)
                    && net.as_deref() == named
            }
            _ => false,
        })
        .count()
        == 1
}

/// Whether the board has one through via here, 0.600 across with a 0.300 hole.
fn has_via(trip: &Trip, place: Point, named: Option<&str>) -> bool {
    trip.back
        .copper
        .iter()
        .filter(|c| match c {
            CopperItem::Via {
                net,
                at,
                diameter,
                drill,
                layers,
                ..
            } => {
                close(*at, place)
                    && near(*diameter, 0.6)
                    && near(*drill, 0.3)
                    && layers.is_none()
                    && net.as_deref() == named
            }
            _ => false,
        })
        .count()
        == 1
}

#[test]
fn every_board_survives_kicad_or_says_what_it_lost() {
    for path in boards() {
        trip(&path, Target::Kicad).check();
    }
}

#[test]
fn every_board_survives_circuit_json_or_says_what_it_lost() {
    for path in boards() {
        trip(&path, Target::Circuit).check();
    }
}

/// Runs a check on every board, and names every board that fails and not only the first.
fn every_board(target: Target, check: fn(&Trip)) {
    let failed: Vec<String> = boards()
        .into_iter()
        .filter(|path| catch_unwind(AssertUnwindSafe(|| check(&trip(path, target)))).is_err())
        .map(|path| path.display().to_string())
        .collect();
    assert!(failed.is_empty(), "{target:?}: {failed:#?}");
}

#[test]
fn what_the_shared_checks_leave_out_is_kept_or_named_too() {
    for target in BOTH {
        every_board(target, board_difference::check_the_rest);
    }
}

/// Circuit JSON goes on to KiCad, and KiCad to Circuit JSON and to KiCad a second time.
#[test]
fn what_comes_back_goes_on_without_a_silent_loss() {
    for target in BOTH {
        every_board(target, board_difference::check_the_next_trip);
    }
}

#[test]
fn tracks_keep_their_recorded_numbers() {
    let ends = (at(10.0, 15.0), at(20.0, 15.0));
    for target in BOTH {
        let trip = named("one-track.PcbDoc", target);
        assert!(
            has_track(&trip, ends.0, ends.1, 0.5, Side::Top, None),
            "{target:?}"
        );
        let trip = named("one-net.PcbDoc", target);
        assert!(
            has_track(&trip, ends.0, ends.1, 0.5, Side::Top, Some("GND")),
            "{target:?}"
        );
    }
}

#[test]
fn resistors_keep_their_recorded_numbers() {
    for (name, turn, face, pads) in [
        (
            "one-resistor.PcbDoc",
            0.0,
            Side::Top,
            [at(24.2, 15.0), at(25.8, 15.0)],
        ),
        (
            "one-rotated-resistor.PcbDoc",
            90.0,
            Side::Top,
            [at(25.0, 14.2), at(25.0, 15.8)],
        ),
        (
            "one-bottom-resistor.PcbDoc",
            180.0,
            Side::Bottom,
            [at(25.8, 15.0), at(24.2, 15.0)],
        ),
    ] {
        for target in BOTH {
            let back = named(name, target).back;
            assert_eq!(back.components.len(), 1, "{name} {target:?}");
            let part = &back.components[0];
            assert_eq!(part.designator, "R1");
            assert!(close(part.at, at(25.0, 15.0)), "{name} {target:?}");
            assert!(same_angle(part.rotation_deg, turn, 360.0), "{name}");
            assert_eq!(part.side, face, "{name} {target:?}");
            if target == Target::Kicad {
                assert_eq!(part.comment, "10k");
                assert_eq!(part.footprint, "R0603-TEST");
            }
            assert_eq!(back.copper.len(), 2, "{name} {target:?}");
            for (place, pin) in pads.into_iter().zip(["1", "2"]) {
                assert!(
                    back.copper.iter().any(|c| match c {
                        CopperItem::Pad {
                            number,
                            layer,
                            at,
                            shape,
                            size_x,
                            size_y,
                            rotation_deg,
                            owner,
                            hole,
                            ..
                        } =>
                            close(*at, place)
                                && number.as_deref() == Some(pin)
                                && *shape == PadShape::Rectangle
                                && near(*size_x, 0.8)
                                && near(*size_y, 1.0)
                                && same_angle(*rotation_deg, turn, 180.0)
                                && side(&back, *layer) == Some(face)
                                && owner.as_deref() == Some("R1")
                                && hole.is_none(),
                        _ => false,
                    }),
                    "{name} {target:?}: {place:?}"
                );
            }
        }
    }
}

#[test]
fn pads_keep_their_recorded_nets() {
    for target in BOTH {
        let back = named("small-board.PcbDoc", target).back;
        for (owner, place, net) in [
            ("R1", at(24.2, 15.0), "N2"),
            ("R1", at(25.8, 15.0), "SIG"),
            ("R2", at(12.2, 22.0), "GND"),
            ("R2", at(13.8, 22.0), "N2"),
        ] {
            assert!(
                back.copper.iter().any(|c| matches!(c,
                    CopperItem::Pad { at, net: n, owner: o, .. }
                    if close(*at, place) && n.as_deref() == Some(net)
                        && o.as_deref() == Some(owner))),
                "{target:?}: {owner} {net} {place:?}"
            );
        }
    }
}

#[test]
fn free_pads_keep_their_recorded_numbers() {
    for target in BOTH {
        let back = named("one-plated-pad.PcbDoc", target).back;
        let [CopperItem::Pad {
            at: place,
            shape: PadShape::Round,
            size_x,
            size_y,
            hole: Some(Hole::Round { diameter }),
            plated: true,
            ..
        }] = back.copper.as_slice()
        else {
            panic!("{target:?}: {:?}", back.copper)
        };
        assert!(close(*place, at(25.0, 15.0)));
        assert!(near(*size_x, 2.0) && near(*size_y, 2.0));
        assert!(near(*diameter, 1.0));

        let back = named("one-rotated-pad.PcbDoc", target).back;
        let [CopperItem::Pad {
            at: place,
            size_x,
            size_y,
            rotation_deg,
            ..
        }] = back.copper.as_slice()
        else {
            panic!("{target:?}: {:?}", back.copper)
        };
        assert!(close(*place, at(25.0, 15.0)));
        assert!(near(*size_x, 2.0) && near(*size_y, 1.0));
        assert!(same_angle(*rotation_deg, 30.0, 180.0), "{rotation_deg}");
    }
}

#[test]
fn vias_keep_their_recorded_nets_and_spans() {
    for target in BOTH {
        let trip = named("small-board.PcbDoc", target);
        assert!(has_via(&trip, at(8.0, 22.0), Some("GND")), "{target:?}");
        assert!(has_via(&trip, at(30.0, 15.0), Some("SIG")), "{target:?}");
        // Two inner planes: the vias still run from face to face.
        let trip = named("four-layer-planes.PcbDoc", target);
        assert!(has_via(&trip, at(10.0, 10.0), Some("GND")), "{target:?}");
        assert!(has_via(&trip, at(10.0, 20.0), Some("VCC")), "{target:?}");
        let copper = trip
            .back
            .layers
            .iter()
            .filter(|l| l.kind == board_model::LayerKind::Copper && l.position.is_some())
            .count();
        assert_eq!(copper, 4, "{target:?}");
    }
}

#[test]
fn arcs_keep_their_recorded_numbers() {
    let center = at(25.0, 15.0);
    // KiCad holds the arc itself, and Circuit JSON short chords of it.
    let back = named("one-arc.PcbDoc", Target::Kicad).back;
    let [CopperItem::TrackArc {
        center: c,
        radius,
        width,
        net,
        ..
    }] = back.copper.as_slice()
    else {
        panic!("{:?}", back.copper)
    };
    assert!(close(*c, center) && near(*radius, 5.0) && near(*width, 0.5));
    assert!(net.is_none());
    let back = named("one-arc.PcbDoc", Target::Circuit).back;
    let mut ends = Vec::new();
    for c in &back.copper {
        let CopperItem::Track {
            from, to, width, ..
        } = c
        else {
            panic!("{c:?}")
        };
        assert!(near(*width, 0.5));
        for p in [from, to] {
            assert!(near((p.x - center.x).hypot(p.y - center.y), 5.0));
        }
        ends.extend([*from, *to]);
    }
    for end in [at(30.0, 15.0), at(25.0, 20.0)] {
        assert_eq!(ends.iter().filter(|p| close(**p, end)).count(), 1);
    }

    // Rounded corners of radius 3 on a 50 by 30 board, and a round cutout of radius 2.
    for target in BOTH {
        let outline = named("outline-with-arcs.PcbDoc", target).back.outline;
        let points: Vec<Point> = outline
            .outer
            .segments
            .iter()
            .filter_map(|s| match s {
                Segment::Line { from, to } => Some([*from, *to]),
                Segment::Arc { .. } => None,
            })
            .flatten()
            .collect();
        for p in [at(3.0, 0.0), at(50.0, 27.0), at(0.0, 3.0), at(47.0, 30.0)] {
            assert!(points.iter().any(|q| close(*q, p)), "{target:?}: {p:?}");
        }
        assert_eq!(outline.cutouts.len(), 1, "{target:?}");
        for s in &outline.cutouts[0].segments {
            let Segment::Arc { center, radius, .. } = s else {
                panic!("{target:?}: {s:?}")
            };
            assert!(close(*center, at(40.0, 15.0)), "{target:?}: {center:?}");
            assert!(near(*radius, 2.0), "{target:?}: {radius}");
        }
    }
}

/// four-layer and four-layer-planes: copper of 0.035, prepregs of 0.071, and a core of 1.510.
#[test]
fn inner_copper_keeps_its_recorded_height() {
    for name in ["four-layer.PcbDoc", "four-layer-planes.PcbDoc"] {
        let back = named(name, Target::Kicad).back;
        assert!(near(back.thickness.unwrap(), 1.812), "{name}");
        let place = |layer: &str| {
            let found = back.layers.iter().find(|l| l.name == layer).unwrap();
            found.position.unwrap()
        };
        let top = place("F.Cu").depth;
        for (layer, below) in [("In1.Cu", 0.106), ("In2.Cu", 1.651), ("B.Cu", 1.757)] {
            let found = place(layer);
            assert!(near(found.depth - top, below), "{name} {layer}: {found:?}");
            assert!(near(found.thickness, 0.035), "{name} {layer}: {found:?}");
        }
    }
}

/// The sheets are for the neutral document. The JSON of a board does not have them.
#[test]
fn the_sheets_of_a_board_are_not_in_its_json() {
    let bytes = std::fs::read(root().join("one-track.PcbDoc")).unwrap();
    let board = altium_pcbdoc::Altium.read(&bytes).unwrap().board;
    assert_eq!(board.strata.len(), 5);
    let json = serde_json::to_value(&board).unwrap();
    assert!(json.get("thickness").is_some() && json.get("strata").is_none());
}

/// One plane, or one half of a split plane, with the area its README.txt numbers give.
struct Plane {
    board: &'static str,
    layer: &'static str,
    net: Option<&'static str>,
    /// Smallest and largest x: 0.508 inside the edge, or 0.25 beside the split line, as saved.
    x: (f64, f64),
    area: f64,
}

/// The areas come from the recorded outline, holes, and plane rules, not from our reader. For
/// `all-features` they are measured on the holes in Altium's own Gerber files of its planes, plus
/// the three pads of step 15 and the cutout, each overlap counted once.
const PLANES: [Plane; 8] = [
    Plane {
        board: "four-layer-planes.PcbDoc",
        layer: "Layer 1",
        net: Some("GND"),
        x: (0.51046, 49.48954),
        area: 1415.630,
    },
    Plane {
        board: "four-layer-planes.PcbDoc",
        layer: "Layer 2",
        net: Some("VCC"),
        x: (0.51046, 24.74784),
        area: 700.747,
    },
    Plane {
        board: "four-layer-planes.PcbDoc",
        layer: "Layer 2",
        net: None,
        x: (25.25216, 49.48954),
        area: 699.974,
    },
    Plane {
        board: "plane-polygon-connect.PcbDoc",
        layer: "Layer 1",
        net: Some("GND"),
        x: (0.51046, 49.48954),
        area: 1412.697,
    },
    Plane {
        board: "plane-polygon-connect.PcbDoc",
        layer: "Layer 2",
        net: Some("VCC"),
        x: (0.51046, 24.74784),
        area: 696.129,
    },
    Plane {
        board: "plane-polygon-connect.PcbDoc",
        layer: "Layer 2",
        net: None,
        x: (25.25216, 49.48954),
        area: 699.974,
    },
    Plane {
        board: "all-features.PcbDoc",
        layer: "Layer 1",
        net: Some("GND"),
        x: (0.51046, 49.48954),
        area: 1281.539,
    },
    Plane {
        board: "all-features.PcbDoc",
        layer: "Layer 2",
        net: Some("+3V3"),
        x: (0.51046, 49.48954),
        area: 1270.827,
    },
];

/// Smallest and largest x of a contour's segment ends.
fn width_of(c: &board_model::Contour) -> (f64, f64) {
    let ends = c.segments.iter().filter_map(|s| match s {
        Segment::Line { from, to } => Some([from.x, to.x]),
        Segment::Arc { .. } => None,
    });
    ends.flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(x), b.max(x))
        })
}

/// The copper area of a region and the length of all its edges.
fn copper_of(contour: &board_model::Contour, holes: &[board_model::Contour]) -> (f64, f64) {
    let (area, edge) = area_and_edge(contour);
    holes
        .iter()
        .map(area_and_edge)
        .fold((area, edge), |(a, e), (hole, more)| (a - hole, e + more))
}

#[test]
fn planes_keep_their_net_layer_and_area_in_circuit_json() {
    for plane in &PLANES {
        let trip = named(plane.board, Target::Circuit);
        let label = format!("{} {} {:?}", plane.board, plane.layer, plane.net);
        let layer = trip
            .source
            .layers
            .iter()
            .position(|l| l.name == plane.layer)
            .unwrap();
        // Layer 1 and Layer 2 lie between the outer copper layers, in that order.
        let inner = plane.layer.replace("Layer ", "inner");
        assert_eq!(trip.target_layer(layer).as_ref(), Some(&inner));
        let found: Vec<_> = trip
            .back
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region {
                    layer: l,
                    contour,
                    holes,
                    net,
                } if trip.back.layers[*l].name == inner
                    && net.as_deref() == plane.net
                    && near(width_of(contour).0, plane.x.0) =>
                {
                    Some((contour, holes))
                }
                _ => None,
            })
            .collect();
        let [(contour, holes)] = found.as_slice() else {
            panic!("{label}: {} regions", found.len())
        };
        assert!(near(width_of(contour).1, plane.x.1), "{label}");
        let (area, edge) = copper_of(contour, holes);
        println!(
            "{label}: area {area:.3}, {} holes, edge {edge:.1}",
            holes.len()
        );
        // Moving every edge by the tolerance changes the area by the length of the edges times it.
        assert!(
            (area - plane.area).abs() <= edge * 0.001,
            "{label}: {area} is not {}",
            plane.area
        );
    }
}

/// The bare planes, with their holes filled, leave as filled copper with their nets.
#[test]
fn bare_planes_leave_in_kicad_as_filled_copper_with_their_net() {
    let mut source = named("four-layer-planes.PcbDoc", Target::Kicad).source;
    for item in &mut source.copper {
        if let CopperItem::Region { holes, .. } = item {
            holes.clear();
        }
    }
    let document = board_neutral::convert(&source, &[]).unwrap();
    let written =
        dutchman_board_format_kicad::encode(&document, &Default::default(), false).unwrap();
    let tree = kicad_pcb::sexpr::parse(std::str::from_utf8(&written.bytes).unwrap()).unwrap();
    // No zone: the source states final copper, not pour settings.
    assert_eq!(tree.children("zone").count(), 0);
    let shapes: Vec<_> = tree
        .children("gr_poly")
        .map(|s| {
            let word = |key: &str| s.child(key).and_then(|c| c.str_at(0)).map(str::to_string);
            (word("layer").unwrap(), word("net"), word("fill").unwrap())
        })
        .filter(|(layer, ..)| layer.starts_with("In"))
        .collect();
    for (layer, net) in [
        ("In1.Cu", Some("GND")),
        ("In2.Cu", Some("VCC")),
        ("In2.Cu", None),
    ] {
        let want = (
            layer.to_string(),
            net.map(str::to_string),
            "yes".to_string(),
        );
        assert_eq!(shapes.iter().filter(|s| **s == want).count(), 1, "{want:?}");
    }
    assert_eq!(shapes.len(), 3, "{shapes:?}");

    let back = kicad_pcb::read_with(&written.bytes, &Default::default())
        .unwrap()
        .board;
    // 28.97908 high, and as wide as each plane.
    for (layer, x) in [
        ("In1.Cu", (0.51046, 49.48954)),
        ("In2.Cu", (0.51046, 24.74784)),
        ("In2.Cu", (25.25216, 49.48954)),
    ] {
        let found = back.copper.iter().any(|c| match c {
            CopperItem::Region {
                layer: l, contour, ..
            } if back.layers[*l].name == layer => {
                let (left, right) = width_of(contour);
                let (area, edge) = area_and_edge(contour);
                near(left, x.0)
                    && near(right, x.1)
                    && (area - (x.1 - x.0) * 28.97908).abs() <= edge * 0.001
            }
            _ => false,
        });
        assert!(found, "{layer} {x:?}");
    }
}

#[test]
fn planes_keep_their_layer_and_area_in_kicad() {
    for plane in &PLANES {
        let trip = named(plane.board, Target::Kicad);
        let label = format!("{} {} {:?}", plane.board, plane.layer, plane.net);
        let inner = plane.layer.replace("Layer ", "In") + ".Cu";
        // The holes join the edge through bridges. A large plane is written in pieces, which
        // together hold the whole plane.
        let found: Vec<_> = trip
            .back
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region {
                    layer,
                    contour,
                    holes,
                    net,
                } if trip.back.layers[*layer].name == inner
                    && net.as_deref() == plane.net
                    && width_of(contour).0 >= plane.x.0 - TOLERANCE
                    && width_of(contour).1 <= plane.x.1 + TOLERANCE =>
                {
                    Some((contour, holes))
                }
                _ => None,
            })
            .collect();
        assert!(!found.is_empty(), "{label}: no region");
        let (left, right) = found.iter().map(|(contour, _)| width_of(contour)).fold(
            (f64::INFINITY, f64::NEG_INFINITY),
            |(a, b), (left, right)| (a.min(left), b.max(right)),
        );
        assert!(near(left, plane.x.0) && near(right, plane.x.1), "{label}");
        let (area, edge) = found
            .iter()
            .map(|(contour, holes)| copper_of(contour, holes))
            .fold((0.0, 0.0), |(a, e), (area, edge)| (a + area, e + edge));
        assert!(
            (area - plane.area).abs() <= edge * 0.001,
            "{label}: {area} is not {}",
            plane.area
        );
    }
}

/// The pins of dense-board as README.txt lists them, "Nets (pins as designator.pad)".
fn dense_pins() -> std::collections::BTreeSet<(String, String)> {
    let readme = include_str!("../../altium-pcbdoc/tests/boards/README.txt");
    let (_, rest) = readme
        .split_once("Nets (pins as designator.pad):")
        .expect("the net list");
    let (list, _) = rest.split_once("Copper: 162").expect("its end");
    let mut net = "";
    let mut pins = std::collections::BTreeSet::new();
    for word in list.split_whitespace() {
        match word.strip_suffix(':') {
            Some(name) => net = name,
            None => assert!(pins.insert((net.to_string(), word.to_string())), "{word}"),
        }
    }
    pins
}

#[test]
fn every_recorded_pin_keeps_its_number_and_net() {
    let expected = dense_pins();
    assert!(expected.contains(&("AIN1".to_string(), "U1.17".to_string())));
    for target in BOTH {
        let back = named("dense-board.PcbDoc", target).back;
        let mut found = std::collections::BTreeSet::new();
        for item in &back.copper {
            let CopperItem::Pad {
                number: Some(number),
                net: Some(net),
                owner: Some(owner),
                ..
            } = item
            else {
                continue;
            };
            assert!(found.insert((net.clone(), format!("{owner}.{number}"))));
        }
        assert_eq!(found, expected, "{target:?}");
    }
}

#[test]
fn free_pads_keep_names_that_are_not_numbers() {
    // README.txt, plane-polygon-connect: pads R, D, and N on GND at y 25.
    for target in BOTH {
        let back = named("plane-polygon-connect.PcbDoc", target).back;
        for (name, x) in [("R", 6.0), ("D", 12.0), ("N", 18.0)] {
            let pads: Vec<_> = back
                .copper
                .iter()
                .filter(|c| matches!(c, CopperItem::Pad { at: p, .. } if close(*p, at(x, 25.0))))
                .collect();
            assert_eq!(pads.len(), 1, "{target:?}: {name}");
            assert_eq!(pads[0].pad_number(), Some(name), "{target:?}");
            assert_eq!(pads[0].net(), Some("GND"), "{target:?}: {name}");
        }
    }
}

/// The one pad of a board that was read back with this number, at this place.
fn numbered_pad<'a>(trip: &'a Trip, name: &str, place: Point) -> &'a CopperItem {
    let pads: Vec<_> = trip
        .back
        .copper
        .iter()
        .filter(|c| match c {
            CopperItem::Pad { at, .. } | CopperItem::PolygonPad { at, .. } => {
                close(*at, place) && c.pad_number() == Some(name)
            }
            _ => false,
        })
        .collect();
    assert_eq!(pads.len(), 1, "{name} at {place:?}");
    pads[0]
}

/// Whether two holes are the same, with the turn of the hole that was read on the board.
fn same_bore(want: Option<Hole>, got: Option<Hole>, turn: f64) -> bool {
    match (want, got) {
        (None, None) => true,
        (Some(Hole::Round { diameter: a }), Some(Hole::Round { diameter: b })) => near(a, b),
        (
            Some(Hole::Slot {
                width,
                length,
                rotation_deg,
            }),
            Some(Hole::Slot {
                width: w,
                length: l,
                rotation_deg: own,
            }),
        ) => near(width, w) && near(length, l) && same_angle(rotation_deg, own + turn, 180.0),
        _ => false,
    }
}

/// Every pad of every board comes back from KiCad, with its shape on each layer, except the two
/// with a square hole. `Trip::check` compares each one that does.
#[test]
fn only_square_holes_keep_a_pad_from_kicad() {
    let (mut left_out, mut drawn, mut layered) = (Vec::new(), 0, 0);
    for path in boards() {
        let trip = trip(&path, Target::Kicad);
        for (i, item) in trip.source.copper.iter().enumerate() {
            let place = match item {
                CopperItem::Pad { at, bottom, .. } => {
                    layered += usize::from(bottom.is_some());
                    at
                }
                CopperItem::PolygonPad { at, .. } => {
                    drawn += 1;
                    at
                }
                _ => continue,
            };
            let reasons = trip.reasons(&trip.pad_path(i, item));
            if reasons.is_empty() {
                continue;
            }
            assert!(
                reasons.len() == 1
                    && reasons[0].contains("square")
                    && reasons[0].contains("KiCad has only round holes and slots"),
                "{}: {item:?}: {reasons:?}",
                path.display()
            );
            let board = path.file_name().unwrap().to_str().unwrap().to_string();
            left_out.push((board, *place));
        }
    }
    // README.txt: SQH of all-features and pad 4 of pad-hole-shapes.
    assert_eq!(left_out.len(), 2, "{left_out:?}");
    for (board, place) in [
        ("all-features.PcbDoc", at(39.6, 4.9)),
        ("pad-hole-shapes.PcbDoc", at(34.0, 15.0)),
    ] {
        assert!(
            left_out.iter().any(|(b, p)| b == board && close(*p, place)),
            "{board}: {left_out:?}"
        );
    }
    // The boards do have such pads: ten octagons, chamfered, and custom pads, the five pads
    // of offset-pads whose copper is not centered on their hole, and two whose back differs.
    assert_eq!((drawn, layered), (15, 2));
}

/// A pad KiCad draws as a custom shape, with its numbers from README.txt.
struct Drawn {
    board: &'static str,
    name: &'static str,
    at: (f64, f64),
    /// Smallest x and y, and largest x and y, of its corners.
    corners: [f64; 4],
    /// The rectangle less its cut corners, or the two rectangles of an L.
    area: f64,
    hole: Option<Hole>,
}

#[test]
fn drawn_pads_keep_their_recorded_numbers_in_kicad() {
    let pad = |board, name, at, corners, area| Drawn {
        board,
        name,
        at,
        corners,
        area,
        hole: None,
    };
    // An octagon cuts a quarter of the shorter side off each corner.
    let header = |name, y: f64| Drawn {
        hole: Some(Hole::Round { diameter: 1.0 }),
        ..pad(
            "all-features.PcbDoc",
            name,
            (3.5, y),
            [2.65, y - 0.85, 4.35, y + 0.85],
            1.7 * 1.7 - 2.0 * 0.425 * 0.425,
        )
    };
    // Turned 30 degrees, the octagon of 1.8 reaches 0.9 cos 30 + 0.45 sin 30 from its center.
    let reach = 0.9 * 0.75f64.sqrt() + 0.225;
    for want in [
        pad(
            "pad-shapes.PcbDoc",
            "4",
            (40.0, 15.0),
            [39.0, 14.5, 41.0, 15.5],
            2.0 - 2.0 * 0.25 * 0.25,
        ),
        pad(
            "pad-shapes.PcbDoc",
            "5",
            (40.0, 24.0),
            [39.25, 23.25, 40.75, 24.75],
            1.5 * 1.5 - 2.0 * 0.375 * 0.375,
        ),
        pad(
            "pad-shapes-custom.PcbDoc",
            "2",
            (20.0, 15.0),
            [19.0, 14.5, 21.0, 15.5],
            2.0 - 0.25 * 0.25,
        ),
        pad(
            "pad-shapes-custom.PcbDoc",
            "3",
            (30.5, 14.5),
            [30.0, 14.0, 33.0, 17.0],
            3.0 + 2.0,
        ),
        header("2", 16.27),
        header("3", 13.73),
        header("4", 11.19),
        Drawn {
            hole: Some(Hole::Slot {
                width: 0.6,
                length: 1.4,
                rotation_deg: 45.0,
            }),
            ..pad(
                "all-features.PcbDoc",
                "OCT",
                (28.3, 8.7),
                [28.3 - reach, 8.7 - reach, 28.3 + reach, 8.7 + reach],
                1.8 * 1.8 - 2.0 * 0.45 * 0.45,
            )
        },
        pad(
            "all-features.PcbDoc",
            "CHF",
            (28.1, 5.2),
            [27.3, 4.7, 28.9, 5.7],
            1.6 - 0.25 * 0.25,
        ),
        pad(
            "all-features.PcbDoc",
            "CUS",
            (35.4, 4.4),
            [35.0, 4.0, 36.6, 5.6],
            1.6 * 0.8 + 0.8 * 0.8,
        ),
    ] {
        let label = format!("{} {}", want.board, want.name);
        let trip = named(want.board, Target::Kicad);
        let CopperItem::PolygonPad {
            layer,
            inner,
            shapes,
            bottom,
            hole,
            plated,
            ..
        } = numbered_pad(&trip, want.name, at(want.at.0, want.at.1))
        else {
            panic!("{label}")
        };
        // The same copper on every layer of a pad with a hole, and on the top of any other.
        let layer = &trip.back.layers[*layer];
        assert!(inner.is_empty() && bottom.is_none(), "{label}");
        let face = want.hole.is_none().then_some(Side::Top);
        assert_eq!(layer.side, face, "{label}");
        assert!(want.hole.is_none() || layer.position.is_none(), "{label}");
        assert!(same_bore(want.hole, *hole, 0.0), "{label}: {hole:?}");
        assert_eq!(*plated, want.hole.is_some(), "{label}");
        // The round anchor lies inside the drawn copper; `Trip::check` tests that.
        let outlines: Vec<_> = shapes
            .iter()
            .filter(|c| !matches!(c.segments.as_slice(), [Segment::Arc { .. }]))
            .collect();
        let [outline] = outlines.as_slice() else {
            panic!("{label}: {shapes:?}")
        };
        let area = area_and_edge(outline).0;
        assert!(near(area, want.area), "{label}: {area} not {}", want.area);
        let mut box_of = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for s in &outline.segments {
            let Segment::Line { from, to } = s else {
                panic!("{label}: {s:?}")
            };
            for p in [from, to] {
                box_of = [
                    box_of[0].min(p.x),
                    box_of[1].min(p.y),
                    box_of[2].max(p.x),
                    box_of[3].max(p.y),
                ];
            }
        }
        for (got, want) in box_of.into_iter().zip(want.corners) {
            assert!(near(got, want), "{label}: {box_of:?}");
        }
    }
}

#[test]
fn pads_with_a_back_of_their_own_keep_both_shapes_in_kicad() {
    // Top diameter, bottom rectangle, and hole. The first board has no inner copper.
    for (board, name, place, front, back, bore, inner_layers) in [
        (
            "pad-stack-tmb.PcbDoc",
            "1",
            at(25.0, 15.0),
            2.0,
            (2.4, 1.6),
            0.8,
            0,
        ),
        (
            "all-features.PcbDoc",
            "TMB",
            at(12.0, 21.0),
            1.4,
            (2.0, 1.2),
            0.6,
            2,
        ),
    ] {
        let trip = named(board, Target::Kicad);
        let CopperItem::Pad {
            layer,
            inner,
            shape: PadShape::Round,
            size_x,
            size_y,
            bottom: Some((PadShape::Rectangle, x, y)),
            rotation_deg,
            hole,
            plated: true,
            ..
        } = numbered_pad(&trip, name, place)
        else {
            panic!("{board}")
        };
        let layer = &trip.back.layers[*layer];
        assert!(layer.side.is_none() && layer.position.is_none(), "{board}");
        assert!(near(*size_x, front) && near(*size_y, front), "{board}");
        assert!(near(*x, back.0) && near(*y, back.1), "{board}");
        assert!(same_angle(*rotation_deg, 0.0, 180.0), "{board}");
        assert!(
            same_bore(Some(Hole::Round { diameter: bore }), *hole, 0.0),
            "{board}: {hole:?}"
        );
        // Our Altium reader gives the inner layers the top shape, and its note says so.
        assert_eq!(inner.len(), inner_layers, "{board}");
        for (_, contours) in inner {
            let [contour] = contours.as_slice() else {
                panic!("{board}: {contours:?}")
            };
            let area = std::f64::consts::PI * front * front / 4.0;
            assert!(near(area_and_edge(contour).0, area), "{board}");
        }
        assert!(
            trip.notes.iter().any(|n| n
                .message
                .contains("have a middle size or shape of their own")),
            "{board}"
        );
    }
}

#[test]
fn turned_slots_keep_their_recorded_numbers_in_kicad() {
    // Pad 3 of pad-hole-shapes has its slot turned 45 degrees. RND of all-features is turned 30
    // degrees, and its slot 15 more.
    for (board, name, place, size, width, length) in [
        ("pad-hole-shapes.PcbDoc", "3", at(25.0, 15.0), 3.0, 0.8, 2.2),
        ("all-features.PcbDoc", "RND", at(34.1, 6.7), 1.8, 0.6, 1.4),
    ] {
        let trip = named(board, Target::Kicad);
        let CopperItem::Pad {
            shape: PadShape::Round,
            size_x,
            size_y,
            bottom: None,
            rotation_deg,
            hole,
            plated: true,
            ..
        } = numbered_pad(&trip, name, place)
        else {
            panic!("{board}")
        };
        assert!(near(*size_x, size) && near(*size_y, size), "{board}");
        let slot = Hole::Slot {
            width,
            length,
            rotation_deg: 45.0,
        };
        assert!(
            same_bore(Some(slot), *hole, *rotation_deg),
            "{board}: {hole:?}"
        );
    }
}
