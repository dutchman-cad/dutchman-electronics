//! The pad and via mask openings of our written Eagle board, in the KiCad and Circuit JSON
//! files we write from it. The numbers are those of its README.txt
//! (`crates/eagle-brd/tests/written-boards/mask-stop`).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![cfg(all(feature = "eagle", feature = "kicad", feature = "tscircuit"))]
use board_model::{Board, CopperItem, InputFormat, Point};
use dutchman_board_core::Budget;
use kicad_pcb::sexpr::parse;
use std::path::Path;

fn source() -> board_model::ReadOutcome {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../eagle-brd/tests/written-boards/mask-stop/mask-stop.brd");
    eagle_brd::Eagle
        .read(&std::fs::read(path).unwrap())
        .unwrap()
}

/// The open faces of each plated pad: its center, the face, and the growth of its opening.
fn openings(board: &Board) -> Vec<(Point, usize, f64)> {
    let mut out = Vec::new();
    for item in &board.copper {
        let CopperItem::Pad {
            at,
            layer,
            hole,
            plated,
            tented,
            mask_expansion,
            ..
        } = item
        else {
            continue;
        };
        if hole.is_some() && !plated {
            continue;
        }
        let side = board.layers.get(*layer).and_then(|l| l.side);
        for (face, on) in [board_model::Side::Top, board_model::Side::Bottom]
            .into_iter()
            .enumerate()
        {
            if tented[face] != Some(true) && (hole.is_some() || side == Some(on)) {
                let by = mask_expansion[face].or(board.solder_mask_expansion);
                out.push((*at, face, by.unwrap()));
            }
        }
    }
    out
}

/// Every open face of `source` is open by as much in `back`.
fn same_openings(source: &Board, back: &Board) {
    let written = openings(back);
    let wanted = openings(source);
    // Six surface pads, and two drilled pads with two faces each.
    assert_eq!(wanted.len(), 10);
    for (at, face, by) in wanted {
        assert!(
            written.iter().any(|(p, f, b)| {
                (p.x - at.x).abs() < 0.001
                    && (p.y - at.y).abs() < 0.001
                    && *f == face
                    && (b - by).abs() < 0.001
            }),
            "({}, {}) face {face}: {by} in {written:?}",
            at.x,
            at.y
        );
    }
}

#[test]
fn kicad_opens_each_pad_and_via_as_read() {
    let source = source();
    let document = board_neutral::convert_read(&source).unwrap();
    let written =
        dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    let back = kicad_pcb::read_with(&written.bytes, &Default::default())
        .unwrap()
        .board;
    same_openings(&source.board, &back);
    // KiCad saves no margin on a via: the one below the board's margin has a circle on each
    // mask layer, of its ring's radius 0.225 and 0.09 more.
    let tree = parse(std::str::from_utf8(&written.bytes).unwrap()).unwrap();
    let radii: Vec<f64> = tree
        .children("gr_circle")
        .filter_map(|c| {
            let (center, end) = (c.child("center")?, c.child("end")?);
            Some(end.num(0)? - center.num(0)?)
        })
        .collect();
    assert_eq!(radii.len(), 2, "{radii:?}");
    assert!(radii.iter().all(|r| (r - 0.315).abs() < 0.001), "{radii:?}");
}

#[test]
fn circuit_json_opens_each_pad_as_read() {
    let source = source();
    let document = board_neutral::convert_read(&source).unwrap();
    let written =
        dutchman_board_format_tscircuit::encode(&document, &Budget::default(), false).unwrap();
    let back = tscircuit_json::CircuitJson
        .read(&written.bytes)
        .unwrap()
        .board;
    same_openings(&source.board, &back);
    // A via has no margin field there, and a note says so.
    let notes = written.notes.iter();
    assert!(notes
        .filter(|n| n.code == "target.feature_dropped")
        .any(|n| n.message.contains("via's solder mask margin")));
}
