//! Keepouts and poured copper written as Circuit JSON and read back. The keepout board is in
//! `board-format/crates/dutchman-board-format-tscircuit/tests/support/keepout_board.rs`. The
//! zone's numbers are those of the README.txt of the KiCad board `k10-zone-cutout`; the Eagle
//! board is a small hand-made one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "eagle", feature = "kicad", feature = "tscircuit"))]
use board_model::{Contour, InputFormat, Segment};
use dutchman_board_core::Budget;
use dutchman_board_model::Document;
use serde_json::Value;

#[path = "../../../board-format/crates/dutchman-board-format-tscircuit/tests/support/keepout_board.rs"]
mod keepout_board;

fn written(document: &Document) -> Vec<u8> {
    let encoded =
        dutchman_board_format_tscircuit::encode(document, &Budget::default(), false).unwrap();
    encoded.bytes
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

/// The least and greatest x and y of a contour's corners, or of its circle.
fn bounds(contour: &Contour) -> [f64; 4] {
    let mut out = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for segment in &contour.segments {
        let (low, high) = match segment {
            Segment::Line { from, .. } => ((from.x, from.y), (from.x, from.y)),
            Segment::Arc { center, radius, .. } => (
                (center.x - radius, center.y - radius),
                (center.x + radius, center.y + radius),
            ),
        };
        out = [
            out[0].min(low.0),
            out[1].min(low.1),
            out[2].max(high.0),
            out[3].max(high.1),
        ];
    }
    out
}

#[test]
fn keepouts_come_back_with_their_areas_layers_and_rules() {
    let document = serde_json::from_value(keepout_board::value()).unwrap();
    let board = tscircuit_json::CircuitJson
        .read(&written(&document))
        .unwrap()
        .board;
    // Area, layers, then whether tracks, vias, pads, poured copper, and parts are kept out.
    let expected: [([f64; 4], &[&str], [bool; 5]); 2] = [
        ([-8.0, -1.0, -4.0, 1.0], &["top", "bottom"], [true; 5]),
        (
            [2.5, -1.5, 5.5, 1.5],
            &["bottom"],
            [false, true, false, true, false],
        ),
    ];
    assert_eq!(board.keepouts.len(), expected.len());
    for (keepout, (area, layers, rules)) in board.keepouts.iter().zip(expected) {
        let found = bounds(&keepout.contour);
        assert!(
            found.iter().zip(area).all(|(a, b)| near(*a, b)),
            "{found:?}"
        );
        assert!(keepout.holes.is_empty());
        let names: Vec<&str> = keepout
            .layers
            .iter()
            .map(|l| board.layers[*l].name.as_str())
            .collect();
        assert_eq!(names, layers);
        let stated = [
            keepout.tracks,
            keepout.vias,
            keepout.pads,
            keepout.pours,
            keepout.parts,
        ];
        assert_eq!(stated, rules.map(Some));
    }
}

/// The only pour of the file written from a document that has one zone.
fn only_pour(document: &Document) -> Value {
    let board = document.boards.values().next().unwrap();
    assert_eq!(board.zones.len(), 1);
    assert!(board.copper_regions.is_empty());
    let elements: Vec<Value> = serde_json::from_slice(&written(document)).unwrap();
    let mut pours: Vec<Value> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_copper_pour")
        .cloned()
        .collect();
    assert_eq!(pours.len(), 1, "{pours:?}");
    let pour = pours.remove(0);
    let net = &pour["source_net_id"];
    assert!(elements
        .iter()
        .any(|e| e["type"] == "source_net" && e["source_net_id"] == *net && e["name"] == "GND"));
    pour
}

#[test]
fn a_kicad_zone_is_its_saved_copper_once() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../kicad-pcb/tests/boards/k10-zone-cutout.kicad_pcb"
    );
    let read = kicad_pcb::KiCad
        .read(&std::fs::read(path).unwrap())
        .unwrap();
    let pour = only_pour(&board_neutral::convert_read(&read).unwrap());
    assert_eq!(pour["layer"], "top");
    assert_eq!(
        pour["brep_shape"]["inner_rings"].as_array().unwrap().len(),
        1
    );
}

#[test]
fn an_eagle_zone_is_its_saved_copper_once() {
    // A 10 mm square pour on GND with a via of its own net and one of another net, which the
    // copper keeps clear of.
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><signals><signal name="GND"><polygon layer="1" width="0.4" isolate="0.3" thermals="no"><vertex x="0" y="0"/><vertex x="10" y="0"/><vertex x="10" y="10"/><vertex x="0" y="10"/></polygon><via x="2" y="5" drill="0.3" diameter="1" extent="1-16"/></signal><signal name="SIG"><via x="6" y="5" drill="0.3" diameter="1" extent="1-16"/></signal></signals></board></drawing></eagle>"#;
    let read = eagle_brd::Eagle.read(xml.as_bytes()).unwrap();
    let pour = only_pour(&board_neutral::convert_read(&read).unwrap());
    assert_eq!(pour["layer"], "top");
    assert_eq!(
        pour["brep_shape"]["inner_rings"].as_array().unwrap().len(),
        1
    );
}
