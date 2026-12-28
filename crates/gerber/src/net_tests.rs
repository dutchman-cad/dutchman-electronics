//! Compare net attributes with the original CC0 board, before layer images are combined.
//! We compare region bounds because the neutral reader separates bridged holes.
#![allow(clippy::unwrap_used)]

use super::*;
use board_model::{CopperItem, InputFormat};
use std::collections::BTreeMap;

fn corners(contour: &board_model::Contour) -> Vec<Point> {
    let bounds = shape::Area::solid(contour.clone()).bounds().unwrap();
    vec![bounds.min, bounds.max]
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= 0.001 && (a.y - b.y).abs() <= 0.001
}

#[test]
fn k10_object_nets_match_kicad_counts_and_positions() {
    let source = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../kicad-pcb/tests/boards/k10-all-features.kicad_pcb"
        ))
        .unwrap()
        .board;
    let mut totals = BTreeMap::new();
    for (number, name, bytes) in [
        (
            0,
            "F.Cu",
            include_bytes!("../tests/boards/kicad-all-features/k10-all-features-F_Cu.gtl")
                .as_slice(),
        ),
        (
            1,
            "In1.Cu",
            include_bytes!("../tests/boards/kicad-all-features/k10-all-features-In1_Cu.g1")
                .as_slice(),
        ),
        (
            2,
            "In2.Cu",
            include_bytes!("../tests/boards/kicad-all-features/k10-all-features-In2_Cu.g2")
                .as_slice(),
        ),
        (
            3,
            "B.Cu",
            include_bytes!("../tests/boards/kicad-all-features/k10-all-features-B_Cu.gbl")
                .as_slice(),
        ),
    ] {
        let layer = source.layers.iter().position(|l| l.name == name).unwrap();
        // Positions and nets come from the original .kicad_pcb, not inferred from
        // the Gerber attributes under test. Each via has one flash on each spanned layer.
        let mut expected = Vec::new();
        for item in &source.copper {
            let Some(net) = item.net() else { continue };
            let value = match item {
                CopperItem::Via { at, layers, .. }
                    if layers.is_none_or(|(first, last)| layer >= first && layer <= last) =>
                {
                    Some(("flash", vec![*at]))
                }
                CopperItem::Pad {
                    layer: l, at, hole, ..
                }
                | CopperItem::PolygonPad {
                    layer: l, at, hole, ..
                } if *l == layer || hole.is_some() => Some(("flash", vec![*at])),
                CopperItem::Track {
                    layer: l, from, to, ..
                } if *l == layer => Some(("draw", vec![*from, *to])),
                CopperItem::TrackArc {
                    layer: l,
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    ..
                } if *l == layer => {
                    let segment = Segment::Arc {
                        center: *center,
                        radius: *radius,
                        start_deg: *start_deg,
                        end_deg: *end_deg,
                        clockwise: false,
                    };
                    let (a, b) = shape::ends(&segment);
                    Some(("draw", vec![a, b]))
                }
                CopperItem::Region {
                    layer: l, contour, ..
                } if *l == layer => Some(("region", corners(contour))),
                _ => None,
            };
            if let Some((kind, points)) = value {
                expected.push((kind, net, points));
            }
        }
        let file = read(bytes).unwrap();
        let mut actual_counts = BTreeMap::new();
        let mut expected_counts = BTreeMap::new();
        for (kind, net, _) in &expected {
            *expected_counts.entry((*kind, *net)).or_insert(0) += 1;
        }
        for object in file.objects.iter().filter(|o| o.dark && o.net.is_some()) {
            let net = object.net.as_deref().unwrap();
            let (kind, points) = match &object.path {
                Some(Path::Stroke(s)) => {
                    let (a, b) = shape::ends(s);
                    ("draw", vec![a, b])
                }
                Some(Path::Region(Some(c))) => ("region", corners(c)),
                Some(Path::Region(None)) => panic!("a region without its contour"),
                None => {
                    let bounds = object.areas.first().unwrap().bounds().unwrap();
                    (
                        "flash",
                        vec![Point {
                            x: (bounds.min.x + bounds.max.x) / 2.0,
                            y: (bounds.min.y + bounds.max.y) / 2.0,
                        }],
                    )
                }
            };
            *actual_counts.entry((kind, net)).or_insert(0) += 1;
            let matched = expected.iter().position(|(k, n, p)| {
                *k == kind
                    && *n == net
                    && p.len() == points.len()
                    && points.iter().all(|a| p.iter().any(|b| close(*a, *b)))
            });
            assert!(
                matched.is_some(),
                "L{} {kind} {net}: {points:?}",
                number + 1
            );
            expected.remove(matched.unwrap());
        }
        assert_eq!(actual_counts, expected_counts, "{name}");
        assert!(expected.is_empty(), "{name}: {expected:?}");
        for ((kind, net), count) in actual_counts {
            *totals
                .entry((kind.to_string(), net.to_string()))
                .or_insert(0) += count;
        }
    }
    // All three object types must be exercised; these names are listed in the source board.
    for (kind, net) in [
        ("flash", "GND"),
        ("flash", "SIG"),
        ("draw", "SIG"),
        ("region", "GND"),
    ] {
        assert!(totals
            .get(&(kind.into(), net.into()))
            .is_some_and(|n| *n > 0));
    }
}
