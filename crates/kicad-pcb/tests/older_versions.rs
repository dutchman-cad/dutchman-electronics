//! Original CC0 probes checked against KiCad's re-save of the same input.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unreachable
)]

use board_model::{Board, CopperItem, InputFormat};
use kicad_pcb::KiCad;
use std::path::Path;

fn read(name: &str) -> Board {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(format!("{name}.kicad_pcb"));
    KiCad.read(&std::fs::read(path).unwrap()).unwrap().board
}

fn canonical(mut board: Board) -> Board {
    // Saving may reorder items; order within each contour and all field values matter.
    board.copper.sort_by_key(|v| format!("{v:?}"));
    board.graphics.sort_by_key(|v| format!("{v:?}"));
    board.texts.sort_by_key(|v| format!("{v:?}"));
    board.components.sort_by_key(|v| format!("{v:?}"));
    board
}

#[test]
fn older_probes_match_their_kicad_10_upgrades() {
    for major in 6..=9 {
        for feature in ["drawing", "footprint", "zone"] {
            let name = format!("older-k{major}-{feature}");
            let board = read(&name);
            assert!((board.thickness.unwrap() - 1.6).abs() < 0.001);
            assert_eq!(board.outline.outer.segments.len(), 4);
            match feature {
                "drawing" => {
                    assert_eq!(board.graphics.len(), 1);
                    assert_eq!(board.texts.len(), 1);
                    assert_eq!(board.texts[0].content, "HI");
                }
                "footprint" => {
                    assert_eq!(board.components.len(), 1);
                    assert_eq!(board.components[0].designator, "R1");
                    assert_eq!(board.components[0].comment, "10k");
                    assert!((board.components[0].at.x - 10.0).abs() < 0.001);
                    assert!((board.components[0].at.y + 5.0).abs() < 0.001);
                    assert_eq!(board.texts.len(), 2);
                    assert_eq!(board.copper.len(), 1);
                }
                "zone" => {
                    assert_eq!(board.copper.len(), 1);
                    let CopperItem::Region { contour, .. } = &board.copper[0] else {
                        unreachable!()
                    };
                    assert_eq!(contour.segments.len(), 4);
                }
                _ => unreachable!(),
            }
            assert_eq!(
                canonical(board),
                canonical(read(&format!("{name}-upgraded"))),
                "{name}"
            );
        }
    }
}
