//! A KiCad file with two boards side by side: our CC0 board `k10-two-boards`, against the numbers
//! in its README.txt.
#![cfg(feature = "kicad")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use board_model::{Board, InputFormat, Outline, Segment};
use dutchman_board_core::Budget;

fn read(bytes: &[u8]) -> board_model::ReadOutcome {
    kicad_pcb::KiCad.read(bytes).unwrap()
}

fn source() -> board_model::ReadOutcome {
    read(include_bytes!(
        "../../kicad-pcb/tests/boards/k10-two-boards.kicad_pcb"
    ))
}

/// The box around an outline of straight lines, in the README's numbers: left, top, right, bottom.
fn extent(o: &Outline) -> [i64; 4] {
    let mut out = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for s in &o.outer.segments {
        let Segment::Line { from, .. } = s else {
            panic!("{s:?}");
        };
        let (x, y) = (from.x - 100.0, -from.y - 100.0);
        let (x, y) = (x.round() as i64, y.round() as i64);
        out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)];
    }
    out
}

fn check_outlines(board: &Board) {
    let found: Vec<([i64; 4], usize)> = board
        .outlines()
        .map(|o| (extent(o), o.cutouts.len()))
        .collect();
    assert_eq!(found, [([0, 0, 40, 30], 1), ([50, 5, 70, 20], 0)]);
}

#[test]
fn both_boards_are_solids_with_their_own_holes() {
    let out = source();
    check_outlines(&out.board);
    let step = board_step::write(&out.board, "two").unwrap();
    assert_eq!(step.text.matches("MANIFOLD_SOLID_BREP").count(), 2);
    let holes: Vec<(f64, f64)> = step
        .holes
        .iter()
        .map(|h| (h.at.x - 100.0, -h.at.y - 100.0))
        .collect();
    assert_eq!(holes, [(10.0, 10.0), (55.0, 12.0)]);
    assert!(
        !step.notes.iter().any(|n| n.message.contains("not cut")),
        "{:?}",
        step.notes
    );
    let said = out.notes.iter().map(|n| n.message.as_str());
    let said: Vec<&str> = said.filter(|m| m.contains("further board(s)")).collect();
    assert_eq!(
        said,
        ["1 further board(s) with an outline of their own on Edge.Cuts were read beside the biggest one"]
    );
}

#[test]
fn the_solder_mask_covers_both_boards() {
    use dutchman_electronics::overlay::{overlays_with_mask, Copper, Mask};
    let board = source().board;
    let (overlays, notes) =
        overlays_with_mask(&board, &[], 1.51, "Board", Copper::Outer, Mask::Flat);
    for name in ["Solder mask top", "Solder mask bottom"] {
        let mask = overlays.iter().find(|o| o["name"] == name).unwrap();
        // One area for each board, open at least at its plated pad.
        let areas = mask["areas"].as_array().unwrap();
        assert_eq!(areas.len(), 2, "{name}: {notes:?}");
        for area in areas {
            let holes = area["holes"].as_array().map_or(0, Vec::len);
            assert!(holes >= 1, "{name}: {holes}");
        }
    }
}

#[test]
fn both_boards_reach_a_kicad_file_and_come_back() {
    let out = source();
    let doc = board_neutral::convert(&out.board, &out.notes).unwrap();
    assert_eq!(doc.boards["board"].boundary.len(), 2);
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    check_outlines(&read(&written.bytes).board);
}
