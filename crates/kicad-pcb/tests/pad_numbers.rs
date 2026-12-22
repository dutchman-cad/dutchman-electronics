//! Pad numbers against the boards' README.txt, for KiCad 9 and KiCad 10 files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{CopperItem, InputFormat};
use kicad_pcb::KiCad;

/// The number and x of each pad, from left to right; every pad lies at y = -115.
fn numbers(name: &str) -> Vec<(f64, Option<String>)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(format!("{name}.kicad_pcb"));
    let out = KiCad.read(&std::fs::read(path).unwrap()).unwrap();
    let mut found: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad { at, number, .. } => {
                assert!((at.y + 115.0).abs() <= 0.001);
                Some((at.x, number.clone()))
            }
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

fn check(name: &str, expected: &[(f64, Option<&str>)]) {
    let found = numbers(name);
    assert_eq!(found.len(), expected.len(), "{name}");
    for ((x, number), (at, wanted)) in found.iter().zip(expected) {
        assert!((x - at).abs() <= 0.001, "{name}: {x}");
        assert_eq!(number.as_deref(), *wanted, "{name}: {x}");
    }
}

#[test]
fn pads_keep_their_numbers_and_an_empty_one_stays_empty() {
    for prefix in ["", "k10-"] {
        check(
            &format!("{prefix}one-resistor"),
            &[(124.2, Some("1")), (125.8, Some("2"))],
        );
        check(
            &format!("{prefix}one-thru-hole-pads"),
            &[(120.0, Some("1")), (125.0, Some("2")), (130.0, Some(""))],
        );
    }
}
