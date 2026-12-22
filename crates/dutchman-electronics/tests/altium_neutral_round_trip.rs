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
use board_model::{Board, CopperItem, Hole, PadShape, Point, Segment, Side};

#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{boards, close, named, near, same_angle, trip, Target, Trip};

const BOTH: [Target; 2] = [Target::Kicad, Target::Circuit];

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
    // A KiCad track needs a net, so the one without a net is dropped with a note there.
    let trip = named("one-track.PcbDoc", Target::Circuit);
    assert!(has_track(&trip, ends.0, ends.1, 0.5, Side::Top, None));
    for target in BOTH {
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
    // The arc has no net, so only Circuit JSON holds it, as short chords.
    let back = named("one-arc.PcbDoc", Target::Circuit).back;
    let center = at(25.0, 15.0);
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
