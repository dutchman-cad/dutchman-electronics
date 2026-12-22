//! Pin names of copper pads against the numbers in the source boards' README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{CopperItem, InputFormat};
use ipc2581::Ipc2581;

#[test]
fn pads_keep_their_pin_names_on_every_layer() {
    for (name, expected) in [
        (
            "k10-one-resistor",
            [(124.2, Some("1")), (125.8, Some("2"))].as_slice(),
        ),
        (
            "k10-one-thru-hole-pads",
            [(120.0, Some("1")), (125.0, Some("2")), (130.0, None)].as_slice(),
        ),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/boards")
            .join(format!("{name}.xml"));
        let out = Ipc2581.read(&std::fs::read(path).unwrap()).unwrap();
        for (x, number) in expected {
            let pads: Vec<_> = out
                .board
                .copper
                .iter()
                .filter(|c| {
                    matches!(c, CopperItem::Pad { at, .. }
                        if (at.x - x).abs() <= 0.001 && (at.y + 115.0).abs() <= 0.001)
                })
                .collect();
            assert!(!pads.is_empty(), "{name}: no pad at {x}");
            for pad in pads {
                assert_eq!(pad.pad_number(), *number, "{name}: {x}");
            }
        }
    }
}
