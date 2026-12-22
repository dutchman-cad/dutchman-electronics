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
use std::path::{Path, PathBuf};

#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{area_and_edge, close, files, near, same_angle, Target, Trip};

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
        // The holes join the edge through bridges, so one contour holds the whole plane.
        let found: Vec<_> = trip
            .back
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region {
                    layer,
                    contour,
                    holes,
                    ..
                } if trip.back.layers[*layer].name == inner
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
