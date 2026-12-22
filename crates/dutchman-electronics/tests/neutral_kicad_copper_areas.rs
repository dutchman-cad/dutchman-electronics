//! Copper regions, zones, and keepouts written as KiCad read back with the same net, layer, and
//! area. The numbers are those of `copper-areas.json` in the neutral examples README.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use board_model::{Contour, CopperItem, Segment};
use dutchman_board_core::Budget;
use dutchman_board_model::Document;

fn corners(contour: &Contour) -> Vec<(f64, f64)> {
    contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => (from.x, from.y),
            other => panic!("not a line: {other:?}"),
        })
        .collect()
}

fn area(points: &[(f64, f64)]) -> f64 {
    let next = points.iter().cycle().skip(1);
    let twice: f64 = points
        .iter()
        .zip(next)
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum();
    (twice / 2.0).abs()
}

/// Every expected corner is present, and there are no others.
fn assert_corners(got: &[(f64, f64)], want: &[(f64, f64)]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for w in want {
        assert!(
            got.iter()
                .any(|g| (g.0 - w.0).abs() < 0.001 && (g.1 - w.1).abs() < 0.001),
            "{w:?} is not in {got:?}"
        );
    }
}

#[test]
fn copper_areas_survive_readback() {
    let doc: Document = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/copper-areas.json"
    ))
    .unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let read = kicad_pcb::read_with(&written.bytes, &Default::default()).unwrap();
    let regions: Vec<_> = read
        .board
        .copper
        .iter()
        .map(|item| match item {
            CopperItem::Region {
                layer,
                contour,
                holes,
                net,
            } => (
                read.board.layers[*layer].name.as_str(),
                net.as_deref(),
                corners(contour),
                holes.iter().map(corners).collect::<Vec<_>>(),
            ),
            other => panic!("not a region: {other:?}"),
        })
        .collect();
    // Exactly the two fills and the plain region: nothing extra, and no stroke round the shape.
    assert_eq!(regions.len(), 3);
    for (layer, net, outer, hole, copper) in [
        (
            "B.Cu",
            Some("GND"),
            vec![(5.0, 5.0), (45.0, 5.0), (45.0, 25.0), (5.0, 25.0)],
            None,
            800.0,
        ),
        (
            "F.Cu",
            Some("SIG"),
            // The bridge starts at a point it adds to the left edge.
            vec![
                (5.0, 5.0),
                (25.0, 5.0),
                (25.0, 25.0),
                (5.0, 25.0),
                (5.0, 10.0),
            ],
            Some(vec![(10.0, 10.0), (20.0, 10.0), (20.0, 20.0), (10.0, 20.0)]),
            300.0,
        ),
        (
            "F.Cu",
            None,
            vec![
                (30.0, 5.0),
                (40.0, 5.0),
                (40.0, 8.0),
                (33.0, 8.0),
                (33.0, 12.0),
                (30.0, 12.0),
            ],
            None,
            42.0,
        ),
    ] {
        let found: Vec<_> = regions
            .iter()
            .filter(|r| r.0 == layer && r.1 == net)
            .collect();
        assert_eq!(found.len(), 1, "{layer} {net:?}");
        let (_, _, got_outer, got_holes) = found[0];
        assert_corners(got_outer, &outer);
        assert_eq!(got_holes.len(), usize::from(hole.is_some()));
        if let Some(hole) = &hole {
            assert_corners(&got_holes[0], hole);
        }
        let got = area(got_outer) - got_holes.iter().map(|h| area(h)).sum::<f64>();
        assert!((got - copper).abs() < 0.001, "{got} is not {copper}");
    }

    // The reader counts a rule area and keeps no geometry, so its numbers come from the file.
    let tree = kicad_pcb::sexpr::parse(std::str::from_utf8(&written.bytes).unwrap()).unwrap();
    let rule_areas: Vec<_> = tree
        .children("zone")
        .filter(|z| z.child("keepout").is_some())
        .collect();
    assert_eq!(rule_areas.len(), 1);
    let rule_area = rule_areas[0];
    assert_eq!(rule_area.child("layer").unwrap().str_at(0), Some("F.Cu"));
    assert!(rule_area.child("net").is_none());
    let points: Vec<(f64, f64)> = rule_area
        .child("polygon")
        .and_then(|p| p.child("pts"))
        .unwrap()
        .children("xy")
        .map(|p| (p.num(0).unwrap(), -p.num(1).unwrap()))
        .collect();
    assert_corners(
        &points,
        &[(30.0, 18.0), (36.0, 18.0), (36.0, 24.0), (30.0, 24.0)],
    );
    assert!((area(&points) - 36.0).abs() < 0.001);
}

/// The exact area inside a contour of lines and arcs, by the boundary integral of each piece.
fn exact_area(contour: &Contour) -> f64 {
    let twice: f64 = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, to } => from.x * to.y - to.x * from.y,
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap();
                let (s0, c0) = start_deg.to_radians().sin_cos();
                let (s1, c1) = (start_deg + sweep).to_radians().sin_cos();
                radius * radius * sweep.to_radians()
                    + radius * (center.x * (s1 - s0) - center.y * (c1 - c0))
            }
        })
        .sum();
    (twice / 2.0).abs()
}

#[test]
fn round_holes_survive_readback() {
    use std::f64::consts::PI;
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/copper-areas.json"
    ))
    .unwrap();
    let round = |x: f64, y: f64, radius: f64| {
        serde_json::json!([[{
            "curve":{"type":"circle","center":{"x":x,"y":y},"radius":radius},"reversed":true
        }]])
    };
    let board = &mut value["boards"]["b1"];
    board["zones"].as_object_mut().unwrap().remove("with_hole");
    // Copper of 40 by 20 mm with a clearance of radius 0.5, and of 42 mm2 with one of radius 1.
    board["zones"]["plain"]["fill"]["regions"]["bot_cu"][0]["holes"] = round(25.0, 15.0, 0.5);
    board["copper_regions"]["ell"]["regions"][0]["holes"] = round(37.0, 6.5, 1.0);
    let doc: Document = serde_json::from_value(value).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let read = kicad_pcb::read_with(&written.bytes, &Default::default()).unwrap();
    assert_eq!(read.board.copper.len(), 2);
    for (name, on_net, separate_holes, want) in [
        ("B.Cu", Some("GND"), 1, 800.0 - PI / 4.0),
        // A graphic is read as the one ring that is written, bridge and all.
        ("F.Cu", None, 0, 42.0 - PI),
    ] {
        let found = read.board.copper.iter().find_map(|item| match item {
            CopperItem::Region {
                layer,
                contour,
                holes,
                net,
            } if read.board.layers[*layer].name == name => Some((contour, holes, net)),
            _ => None,
        });
        let (contour, holes, net) = found.unwrap();
        assert_eq!(net.as_deref(), on_net);
        assert_eq!(holes.len(), separate_holes);
        let got = exact_area(contour) - holes.iter().map(exact_area).sum::<f64>();
        assert!((got - want).abs() < 0.001, "{name}: {got} is not {want}");
    }
}

/// 40 by 30 with a notch of 10 by 10, a 3 by 3 hole, and a triangle of 3. The long sides of the
/// notch are 0.000000002 mm off level, and each hole starts almost level with one of them.
#[test]
fn copper_beside_an_almost_level_edge_survives_readback() {
    let contour = |corners: &[[f64; 2]]| -> serde_json::Value {
        let next = corners.iter().cycle().skip(1);
        corners
            .iter()
            .zip(next)
            .map(|(a, b)| {
                serde_json::json!({"curve":{
                    "type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}
                }})
            })
            .collect()
    };
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/copper-areas.json"
    ))
    .unwrap();
    let board = &mut value["boards"]["b1"];
    board["zones"] = serde_json::json!({});
    board["copper_regions"]["ell"]["regions"] = serde_json::json!([{
        "outer": contour(&[
            [0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0], [0.0, 20.0],
            [10.0, 20.000_000_002], [10.0, 9.999_999_998], [0.0, 10.0],
        ]),
        "holes": [
            contour(&[
                [15.0, 20.000_000_002_5], [15.0, 23.0], [18.0, 23.0], [18.0, 20.000_000_002_5],
            ]),
            contour(&[[15.0, 9.999_999_997_5], [18.0, 9.0], [18.0, 7.0]]),
        ],
    }]);
    let doc: Document = serde_json::from_value(value).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let read = kicad_pcb::read_with(&written.bytes, &Default::default()).unwrap();
    let [CopperItem::Region {
        layer,
        contour,
        holes,
        ..
    }] = read.board.copper.as_slice()
    else {
        panic!("not one region: {:?}", read.board.copper);
    };
    assert_eq!(read.board.layers[*layer].name, "F.Cu");
    let got = exact_area(contour) - holes.iter().map(exact_area).sum::<f64>();
    let want = 1200.0 - 100.0 - 9.0 - 3.0;
    assert!((got - want).abs() < 0.001, "{got} is not {want}");
    let ends = corners(contour);
    for want in [
        (40.0, 30.0),
        (10.0, 20.0),
        (15.0, 20.0),
        (18.0, 23.0),
        (15.0, 10.0),
        (18.0, 7.0),
    ] {
        assert!(
            ends.iter()
                .any(|g| (g.0 - want.0).abs() < 0.001 && (g.1 - want.1).abs() < 0.001),
            "{want:?} is not in {ends:?}"
        );
    }
}
