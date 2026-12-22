#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use board_model::{CopperItem, InputFormat};
use eagle_brd::Eagle;

// Expected items below come from each named CC0 .brd XML, independently of the reader.
// Counts include unconnected package pads (None). Polygon positions are the
// lower-left fill bounds: vertex minimum minus half the saved stroke width.
fn check(board: &str, expected: &[(u8, Option<&str>, f64, f64)]) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/fusion")
        .join(board)
        .join(format!("{board}.brd"));
    let outcome = Eagle.read(&std::fs::read(path).unwrap()).unwrap();
    let mut actual = Vec::new();
    for item in &outcome.board.copper {
        let (kind, x, y) = match item {
            CopperItem::Track { from, .. } => (0, from.x, from.y),
            CopperItem::TrackArc {
                center,
                radius,
                start_deg,
                ..
            } => (
                1,
                center.x + radius * start_deg.to_radians().cos(),
                center.y + radius * start_deg.to_radians().sin(),
            ),
            CopperItem::Via { at, .. } => (2, at.x, at.y),
            CopperItem::Pad {
                at,
                size_x,
                plated,
                hole,
                ..
            } => {
                if *size_x == 0.0 || (hole.is_some() && !plated) {
                    continue;
                }
                (3, at.x, at.y)
            }
            CopperItem::PolygonPad { at, .. } => (3, at.x, at.y),
            CopperItem::Region { contour, .. } => {
                let mut x = f64::INFINITY;
                let mut y = f64::INFINITY;
                for segment in &contour.segments {
                    if let board_model::Segment::Line { from, to } = segment {
                        x = x.min(from.x).min(to.x);
                        y = y.min(from.y).min(to.y);
                    }
                }
                (4, x, y)
            }
        };
        actual.push((kind, item.net(), x, y));
    }
    // Compare counts per kind and net, including unexpected or missing names.
    let counts = |items: &[(u8, Option<&str>, f64, f64)]| {
        let mut counts = std::collections::BTreeMap::new();
        for (kind, net, _, _) in items {
            *counts
                .entry((*kind, net.map(str::to_owned)))
                .or_insert(0usize) += 1;
        }
        counts
    };
    assert_eq!(counts(&actual), counts(expected), "{board}: net counts");
    // Match every item, which also checks at least one position for every net.
    for &(kind, net, x, y) in expected {
        let index = actual
            .iter()
            .position(|&(k, n, ax, ay)| {
                k == kind && n == net && (ax - x).abs() <= 0.001 && (ay - y).abs() <= 0.001
            })
            .unwrap_or_else(|| panic!("{board}: missing {kind} {net:?} at ({x}, {y})"));
        actual.swap_remove(index);
    }
    assert!(actual.is_empty(), "{board}: unexpected copper");
}
#[test]
fn f01_outline_net_names() {
    // Source: tests/boards/fusion/f01-outline/f01-outline.brd.
    check("f01-outline", &[]);
}
#[test]
fn f02_track_via_net_names() {
    // Source: tests/boards/fusion/f02-track-via/f02-track-via.brd.
    check(
        "f02-track-via",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
        ],
    );
}
#[test]
fn f03_smd_net_names() {
    // Source: tests/boards/fusion/f03-smd/f03-smd.brd.
    check(
        "f03-smd",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
            (3, None, 19.979043750, 20.000000000), // XML contactref and element R1 package pad 1.
            (3, None, 20.020956250, 20.000000000), // XML contactref and element R1 package pad 2.
        ],
    );
}
#[test]
fn f04_tht_net_names() {
    // Source: tests/boards/fusion/f04-tht/f04-tht.brd.
    check(
        "f04-tht",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
            (3, None, 19.979043750, 20.000000000), // XML contactref and element R1 package pad 1.
            (3, None, 20.020956250, 20.000000000), // XML contactref and element R1 package pad 2.
            (3, None, 8.000000000, 22.000000000),  // XML contactref and element J1 package pad 1.
            (3, None, 8.129031250, 22.000000000),  // XML contactref and element J1 package pad 2.
        ],
    );
}
#[test]
fn f05_bottom_rotated_net_names() {
    // Source: tests/boards/fusion/f05-bottom-rotated/f05-bottom-rotated.brd.
    check(
        "f05-bottom-rotated",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
            (3, None, 19.979043750, 20.000000000), // XML contactref and element R1 package pad 1.
            (3, None, 20.020956250, 20.000000000), // XML contactref and element R1 package pad 2.
            (3, None, 8.000000000, 22.000000000),  // XML contactref and element J1 package pad 1.
            (3, None, 8.129031250, 22.000000000),  // XML contactref and element J1 package pad 2.
            (3, None, 30.000000000, 5.979043750),  // XML contactref and element R2 package pad 1.
            (3, None, 30.000000000, 6.020956250),  // XML contactref and element R2 package pad 2.
            (3, None, 36.000000000, 6.020956250),  // XML contactref and element R3 package pad 1.
            (3, None, 36.000000000, 5.979043750),  // XML contactref and element R3 package pad 2.
            (3, None, 12.000000000, 15.979043750), // XML contactref and element R4 package pad 1.
            (3, None, 12.000000000, 16.020956250), // XML contactref and element R4 package pad 2.
            (3, None, 16.000000000, 16.020956250), // XML contactref and element R5 package pad 1.
            (3, None, 16.000000000, 15.979043750), // XML contactref and element R5 package pad 2.
        ],
    );
}
#[test]
fn f06_polygon_net_names() {
    // Source: tests/boards/fusion/f06-polygon/f06-polygon.brd.
    check(
        "f06-polygon",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
            (4, Some("GND"), 28.000000000, 16.000000000), // XML signal polygon vertices and width.
            (3, None, 19.979043750, 20.000000000), // XML contactref and element R1 package pad 1.
            (3, None, 20.020956250, 20.000000000), // XML contactref and element R1 package pad 2.
            (3, None, 8.000000000, 22.000000000),  // XML contactref and element J1 package pad 1.
            (3, None, 8.129031250, 22.000000000),  // XML contactref and element J1 package pad 2.
            (3, None, 30.000000000, 5.979043750),  // XML contactref and element R2 package pad 1.
            (3, None, 30.000000000, 6.020956250),  // XML contactref and element R2 package pad 2.
            (3, None, 36.000000000, 6.020956250),  // XML contactref and element R3 package pad 1.
            (3, None, 36.000000000, 5.979043750),  // XML contactref and element R3 package pad 2.
            (3, None, 12.000000000, 15.979043750), // XML contactref and element R4 package pad 1.
            (3, None, 12.000000000, 16.020956250), // XML contactref and element R4 package pad 2.
            (3, None, 16.000000000, 16.020956250), // XML contactref and element R5 package pad 1.
            (3, None, 16.000000000, 15.979043750), // XML contactref and element R5 package pad 2.
        ],
    );
}
#[test]
fn f08_4layer_net_names() {
    // Source: tests/boards/fusion/f08-4layer/f08-4layer.brd.
    check(
        "f08-4layer",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
            (4, Some("GND"), 28.000000000, 16.000000000), // XML signal polygon vertices and width.
            (3, None, 19.979043750, 20.000000000), // XML contactref and element R1 package pad 1.
            (3, None, 20.020956250, 20.000000000), // XML contactref and element R1 package pad 2.
            (3, None, 8.000000000, 22.000000000),  // XML contactref and element J1 package pad 1.
            (3, None, 8.129031250, 22.000000000),  // XML contactref and element J1 package pad 2.
            (3, None, 30.000000000, 5.979043750),  // XML contactref and element R2 package pad 1.
            (3, None, 30.000000000, 6.020956250),  // XML contactref and element R2 package pad 2.
            (3, None, 36.000000000, 6.020956250),  // XML contactref and element R3 package pad 1.
            (3, None, 36.000000000, 5.979043750),  // XML contactref and element R3 package pad 2.
            (3, None, 12.000000000, 15.979043750), // XML contactref and element R4 package pad 1.
            (3, None, 12.000000000, 16.020956250), // XML contactref and element R4 package pad 2.
            (3, None, 16.000000000, 16.020956250), // XML contactref and element R5 package pad 1.
            (3, None, 16.000000000, 15.979043750), // XML contactref and element R5 package pad 2.
        ],
    );
}
#[test]
fn f09_blind_buried_net_names() {
    // Source: tests/boards/fusion/f09-blind-buried/f09-blind-buried.brd.
    check(
        "f09-blind-buried",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
            (2, Some("B1"), 45.000000000, 14.000000000), // XML signal via x/y.
            (4, Some("GND"), 28.000000000, 16.000000000), // XML signal polygon vertices and width.
            (3, None, 19.979043750, 20.000000000), // XML contactref and element R1 package pad 1.
            (3, None, 20.020956250, 20.000000000), // XML contactref and element R1 package pad 2.
            (3, None, 8.000000000, 22.000000000),  // XML contactref and element J1 package pad 1.
            (3, None, 8.129031250, 22.000000000),  // XML contactref and element J1 package pad 2.
            (3, None, 30.000000000, 5.979043750),  // XML contactref and element R2 package pad 1.
            (3, None, 30.000000000, 6.020956250),  // XML contactref and element R2 package pad 2.
            (3, None, 36.000000000, 6.020956250),  // XML contactref and element R3 package pad 1.
            (3, None, 36.000000000, 5.979043750),  // XML contactref and element R3 package pad 2.
            (3, None, 12.000000000, 15.979043750), // XML contactref and element R4 package pad 1.
            (3, None, 12.000000000, 16.020956250), // XML contactref and element R4 package pad 2.
            (3, None, 16.000000000, 16.020956250), // XML contactref and element R5 package pad 1.
            (3, None, 16.000000000, 15.979043750), // XML contactref and element R5 package pad 2.
        ],
    );
}
#[test]
fn f10_custom_part_net_names() {
    // Source: tests/boards/fusion/f10-custom-part/f10-custom-part.brd.
    check(
        "f10-custom-part",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
            (2, Some("B1"), 45.000000000, 14.000000000), // XML signal via x/y.
            (4, Some("GND"), 28.000000000, 16.000000000), // XML signal polygon vertices and width.
            (3, None, 19.979043750, 20.000000000), // XML contactref and element R1 package pad 1.
            (3, None, 20.020956250, 20.000000000), // XML contactref and element R1 package pad 2.
            (3, None, 8.000000000, 22.000000000),  // XML contactref and element J1 package pad 1.
            (3, None, 8.129031250, 22.000000000),  // XML contactref and element J1 package pad 2.
            (3, None, 30.000000000, 5.979043750),  // XML contactref and element R2 package pad 1.
            (3, None, 30.000000000, 6.020956250),  // XML contactref and element R2 package pad 2.
            (3, None, 36.000000000, 6.020956250),  // XML contactref and element R3 package pad 1.
            (3, None, 36.000000000, 5.979043750),  // XML contactref and element R3 package pad 2.
            (3, None, 12.000000000, 15.979043750), // XML contactref and element R4 package pad 1.
            (3, None, 12.000000000, 16.020956250), // XML contactref and element R4 package pad 2.
            (3, None, 16.000000000, 16.020956250), // XML contactref and element R5 package pad 1.
            (3, None, 16.000000000, 15.979043750), // XML contactref and element R5 package pad 2.
            (3, None, 37.975868750, 9.974600000),  // XML contactref and element U1 package pad 1.
            (3, None, 38.024131250, 9.974600000),  // XML contactref and element U1 package pad 2.
            (3, None, 38.000000000, 10.025400000), // XML contactref and element U1 package pad 3.
        ],
    );
}
#[test]
fn f11_schematic_net_names() {
    // Source: tests/boards/fusion/f11-schematic/f11-schematic.brd.
    check(
        "f11-schematic",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
            (2, Some("B1"), 45.000000000, 14.000000000), // XML signal via x/y.
            (4, Some("GND"), 28.000000000, 16.000000000), // XML signal polygon vertices and width.
            (3, None, 19.979043750, 20.000000000), // XML contactref and element R1 package pad 1.
            (3, None, 20.020956250, 20.000000000), // XML contactref and element R1 package pad 2.
            (3, None, 30.000000000, 5.979043750),  // XML contactref and element R2 package pad 1.
            (3, None, 30.000000000, 6.020956250),  // XML contactref and element R2 package pad 2.
            (3, None, 36.000000000, 6.020956250),  // XML contactref and element R3 package pad 1.
            (3, None, 36.000000000, 5.979043750),  // XML contactref and element R3 package pad 2.
            (3, None, 8.000000000, 22.000000000),  // XML contactref and element J1 package pad 1.
            (3, None, 8.129031250, 22.000000000),  // XML contactref and element J1 package pad 2.
            (3, None, 12.000000000, 15.979043750), // XML contactref and element R4 package pad 1.
            (3, None, 12.000000000, 16.020956250), // XML contactref and element R4 package pad 2.
            (3, None, 16.000000000, 16.020956250), // XML contactref and element R5 package pad 1.
            (3, None, 16.000000000, 15.979043750), // XML contactref and element R5 package pad 2.
            (3, None, 37.975868750, 9.974600000),  // XML contactref and element U1 package pad 1.
            (3, None, 38.024131250, 9.974600000),  // XML contactref and element U1 package pad 2.
            (3, None, 38.000000000, 10.025400000), // XML contactref and element U1 package pad 3.
        ],
    );
}
#[test]
fn f12_design_rules_net_names() {
    // Source: tests/boards/fusion/f12-design-rules/f12-design-rules.brd.
    check(
        "f12-design-rules",
        &[
            (0, Some("SIG"), 8.000000000, 8.000000000), // XML signal wire endpoint.
            (1, Some("SIG"), 20.000000000, 8.000000000), // XML signal wire endpoint.
            (0, Some("SIG"), 24.000000000, 12.000000000), // XML signal wire endpoint.
            (2, Some("SIG"), 24.000000000, 12.000000000), // XML signal via x/y.
            (2, Some("B1"), 45.000000000, 14.000000000), // XML signal via x/y.
            (4, Some("GND"), 28.000000000, 16.000000000), // XML signal polygon vertices and width.
            (3, None, 19.979043750, 20.000000000), // XML contactref and element R1 package pad 1.
            (3, None, 20.020956250, 20.000000000), // XML contactref and element R1 package pad 2.
            (3, None, 30.000000000, 5.979043750),  // XML contactref and element R2 package pad 1.
            (3, None, 30.000000000, 6.020956250),  // XML contactref and element R2 package pad 2.
            (3, None, 36.000000000, 6.020956250),  // XML contactref and element R3 package pad 1.
            (3, None, 36.000000000, 5.979043750),  // XML contactref and element R3 package pad 2.
            (3, None, 8.000000000, 22.000000000),  // XML contactref and element J1 package pad 1.
            (3, None, 8.129031250, 22.000000000),  // XML contactref and element J1 package pad 2.
            (3, None, 12.000000000, 15.979043750), // XML contactref and element R4 package pad 1.
            (3, None, 12.000000000, 16.020956250), // XML contactref and element R4 package pad 2.
            (3, None, 16.000000000, 16.020956250), // XML contactref and element R5 package pad 1.
            (3, None, 16.000000000, 15.979043750), // XML contactref and element R5 package pad 2.
            (3, None, 37.975868750, 9.974600000),  // XML contactref and element U1 package pad 1.
            (3, None, 38.024131250, 9.974600000),  // XML contactref and element U1 package pad 2.
            (3, None, 38.000000000, 10.025400000), // XML contactref and element U1 package pad 3.
        ],
    );
}
#[test]
fn f13_via_rings_net_names() {
    // Source: tests/boards/fusion/f13-via-rings/f13-via-rings.brd. Its signal wires are
    // zero-width airwires on layer 19 (Unrouted), not copper, so only the vias carry SIG.
    check(
        "f13-via-rings",
        &[
            (2, Some("SIG"), 6.000000000, 15.000000000), // XML signal via x/y.
            (2, Some("SIG"), 12.000000000, 15.000000000), // XML signal via x/y.
            (2, Some("SIG"), 18.000000000, 15.000000000), // XML signal via x/y.
            (2, Some("SIG"), 24.000000000, 15.000000000), // XML signal via x/y.
            (2, Some("SIG"), 30.000000000, 15.000000000), // XML signal via x/y.
            (2, Some("SIG"), 36.000000000, 15.000000000), // XML signal via x/y.
        ],
    );
}

#[test]
fn contactrefs_name_smd_round_and_polygon_pads() {
    // Original synthetic XML: each of three pad kinds belongs to a different
    // signal; a fourth pad is deliberately unconnected. Positions are the
    // element origin (10, 20) plus each package pad's local x/y below.
    let xml = r#"<eagle version="9"><drawing><layers>
<layer number="1" name="Top" active="yes"/>
<layer number="16" name="Bottom" active="yes"/>
</layers><board><libraries><library name="L"><packages><package name="P">
<smd name="1" x="1" y="0" dx="1" dy="1" layer="1"/>
<pad name="2" x="2" y="0" drill="0.4" diameter="1"/>
<pad name="3" x="3" y="0" drill="0.4" diameter="1" shape="octagon"/>
<smd name="4" x="4" y="0" dx="1" dy="1" layer="1"/>
</package></packages></library></libraries><elements>
<element name="U1" library="L" package="P" x="10" y="20"/>
</elements><signals>
<signal name="SMD"><contactref element="U1" pad="1"/></signal>
<signal name="ROUND"><contactref element="U1" pad="2"/></signal>
<signal name="OCTAGON"><contactref element="U1" pad="3"/></signal>
</signals></board></drawing></eagle>"#;
    let outcome = Eagle.read(xml.as_bytes()).unwrap();
    assert_eq!(outcome.board.copper.len(), 4);
    for (net, x, number) in [
        (Some("SMD"), 11.0, "1"),
        (Some("ROUND"), 12.0, "2"),
        (Some("OCTAGON"), 13.0, "3"),
        (None, 14.0, "4"),
    ] {
        let items: Vec<_> = outcome
            .board
            .copper
            .iter()
            .filter(|item| item.net() == net)
            .collect();
        assert_eq!(items.len(), 1);
        // The package pad's name, whether or not a signal uses the pad.
        assert_eq!(items[0].pad_number(), Some(number));
        let at = match items[0] {
            CopperItem::Pad { at, .. } | CopperItem::PolygonPad { at, .. } => at,
            _ => panic!("expected package pad"),
        };
        assert!((at.x - x).abs() <= 0.001 && (at.y - 20.0).abs() <= 0.001);
    }
}

#[test]
fn package_pads_keep_their_names() {
    // f04-tht.brd: R1 at (20, 20) and J1 at (8, 22), each with package pads 1 and 2.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/fusion/f04-tht/f04-tht.brd");
    let outcome = Eagle.read(&std::fs::read(path).unwrap()).unwrap();
    for (x, y, number) in [
        (19.97904375, 20.0, "1"),
        (20.02095625, 20.0, "2"),
        (8.0, 22.0, "1"),
        (8.12903125, 22.0, "2"),
    ] {
        let found: Vec<_> = outcome
            .board
            .copper
            .iter()
            .filter(|c| {
                matches!(c, CopperItem::Pad { at, .. }
                    if (at.x - x).abs() <= 0.001 && (at.y - y).abs() <= 0.001)
            })
            .collect();
        assert_eq!(found.len(), 1, "({x}, {y})");
        assert_eq!(found[0].pad_number(), Some(number), "({x}, {y})");
    }
}
