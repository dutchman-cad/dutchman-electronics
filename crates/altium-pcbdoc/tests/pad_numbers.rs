//! Pad numbers and pin names against the names and places in tests/boards/README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use altium_pcbdoc::Altium;
use board_model::{CopperItem, InputFormat};

/// Each pad's number and place, and whether it is a polygon pad.
fn check(name: &str, expected: &[(&str, f64, f64, bool)]) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    let out = Altium.read(&std::fs::read(path).unwrap()).unwrap();
    for (number, x, y, polygon) in expected {
        let found: Vec<_> = out
            .board
            .copper
            .iter()
            .filter(|c| match c {
                CopperItem::Pad { at, .. } | CopperItem::PolygonPad { at, .. } => {
                    (at.x - x).abs() <= 0.001 && (at.y - y).abs() <= 0.001
                }
                _ => false,
            })
            .collect();
        assert_eq!(found.len(), 1, "{name}: pad {number}");
        assert_eq!(found[0].pad_number(), Some(*number), "{name}: ({x}, {y})");
        assert_eq!(
            matches!(found[0], CopperItem::PolygonPad { .. }),
            *polygon,
            "{name}: pad {number}"
        );
    }
}

#[test]
fn component_pads_keep_their_numbers_when_turned_and_flipped() {
    for (name, one, two) in [
        ("one-resistor.PcbDoc", (24.2, 15.0), (25.8, 15.0)),
        ("one-rotated-resistor.PcbDoc", (25.0, 14.2), (25.0, 15.8)),
        ("one-bottom-resistor.PcbDoc", (25.8, 15.0), (24.2, 15.0)),
    ] {
        check(
            name,
            &[("1", one.0, one.1, false), ("2", two.0, two.1, false)],
        );
    }
}

#[test]
fn free_pads_keep_names_that_are_not_numbers() {
    check(
        "plane-polygon-connect.PcbDoc",
        &[
            ("R", 6.0, 25.0, false),
            ("D", 12.0, 25.0, false),
            ("N", 18.0, 25.0, false),
        ],
    );
    let mask: Vec<_> = ["P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8"]
        .into_iter()
        .zip([13.0, 17.0, 21.0, 25.0, 29.0, 33.0, 37.0, 41.0])
        .map(|(name, x)| (name, x, 15.0, false))
        .collect();
    check("pad-mask-overrides.PcbDoc", &mask);
}

#[test]
fn octagons_and_custom_pads_keep_their_numbers() {
    check(
        "pad-shapes.PcbDoc",
        &[
            ("1", 10.0, 15.0, false),
            ("4", 40.0, 15.0, true),
            ("5", 40.0, 24.0, true),
            ("6", 20.0, 24.0, false),
        ],
    );
    check(
        "pad-shapes-custom.PcbDoc",
        &[("1", 10.0, 15.0, false), ("2", 20.0, 15.0, true)],
    );
}
