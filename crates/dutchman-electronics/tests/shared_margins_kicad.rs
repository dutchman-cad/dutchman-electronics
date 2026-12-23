//! A KiCad board's solder mask and paste margins that the board or a footprint sets for many pads
//! stay where they are when the board goes to KiCad again, and every opening stays as it was.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use board_model::{Board, CopperItem, InputFormat, PadPaste};
use dutchman_board_core::Budget;

/// A footprint with two surface pads; `own` are the settings of the second one.
fn footprint(designator: &str, x: f64, settings: &str, own: &str) -> String {
    format!(
        "(footprint \"t:two\" (layer \"F.Cu\") (at {x} 10) {settings}\n\
         (property \"Reference\" \"{designator}\" (at 0 -3) (layer \"F.SilkS\")\n\
           (effects (font (size 1 1) (thickness 0.15))))\n\
         (pad \"1\" smd rect (at -2 0) (size 2 1) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\"))\n\
         (pad \"2\" smd rect (at 2 0) (size 2 1) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") {own}))\n"
    )
}

fn source() -> String {
    let own = "(solder_mask_margin 0.2) (solder_paste_margin -0.1)";
    format!(
        "(kicad_pcb (version 20241229) (generator \"pcbnew\") (generator_version \"9.0\")\n\
         (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (1 \"F.Mask\" user) (3 \"B.Mask\" user)\n\
           (13 \"F.Paste\" user) (15 \"B.Paste\" user) (5 \"F.SilkS\" user) (25 \"Edge.Cuts\" user))\n\
         (setup (pad_to_mask_clearance 0.05) (pad_to_paste_clearance -0.02)\n\
           (pad_to_paste_clearance_ratio -0.08))\n\
         {}{}\
         (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type default)) (fill no)\n\
           (layer \"Edge.Cuts\")))\n",
        footprint(
            "U1",
            10.0,
            "(solder_mask_margin 0.1) (solder_paste_margin -0.03)",
            own
        ),
        footprint("U2", 25.0, "", own),
    )
}

/// Each pad's place, mask expansion, and paste margin and ratio, from left to right.
fn openings(board: &Board) -> Vec<[f64; 4]> {
    let mut out: Vec<[f64; 4]> = board
        .copper
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let CopperItem::Pad {
                at, mask_expansion, ..
            } = item
            else {
                return None;
            };
            let mask = mask_expansion[0]
                .or(board.solder_mask_expansion)
                .unwrap_or(0.0);
            let (paste, ratio) = match board.pad_paste.get(&i)? {
                PadPaste::Rule(value) | PadPaste::Own(value) => (*value, 0.0),
                PadPaste::Scaled {
                    expansion, ratio, ..
                } => (*expansion, *ratio),
                PadPaste::Off => return None,
            };
            Some([at.x, mask, paste, ratio])
        })
        .collect();
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out
}

#[test]
fn shared_margins_stay_shared_and_openings_stay() {
    let source = kicad_pcb::KiCad.read(source().as_bytes()).unwrap();
    let document = board_neutral::convert(&source.board, &source.notes).unwrap();
    let written =
        dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&written.bytes).unwrap();
    let back = kicad_pcb::KiCad.read(&written.bytes).unwrap().board;

    let wanted = [
        // U1: its footprint's margins, then the pad's own.
        [8.0, 0.1, -0.03, -0.08],
        [12.0, 0.2, -0.1, -0.08],
        // U2: the board's, then the pad's own.
        [23.0, 0.05, -0.02, -0.08],
        [27.0, 0.2, -0.1, -0.08],
    ];
    for board in [&source.board, &back] {
        let found = openings(board);
        assert_eq!(found.len(), wanted.len(), "{found:?}\n{text}");
        for (found, wanted) in found.iter().zip(wanted) {
            let near = found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-6);
            assert!(near, "{found:?} is not {wanted:?}\n{text}");
        }
    }

    // Each setting is written once, where the source has it.
    assert!(
        text.contains(
            "(pad_to_mask_clearance 0.05) (pad_to_paste_clearance -0.02) \
             (pad_to_paste_clearance_ratio -0.08)"
        ),
        "{text}"
    );
    assert_eq!(
        text.matches("(solder_mask_margin 0.1)").count(),
        1,
        "{text}"
    );
    assert_eq!(
        text.matches("(solder_paste_margin -0.03)").count(),
        1,
        "{text}"
    );
    assert_eq!(text.matches("(solder_mask_margin ").count(), 3, "{text}");
    assert_eq!(text.matches("(solder_paste_margin ").count(), 3, "{text}");
    assert_eq!(back.footprint_mask.len(), 1);
    assert_eq!(back.footprint_paste.len(), 1);
    assert!(written
        .notes
        .iter()
        .all(|n| !n.message.contains("shared setting")));
    // The document's notes that the board rules were applied to each pad are not true of it.
    let applied: Vec<_> = document
        .notes
        .iter()
        .filter(|n| dutchman_board_format_kicad::keeps_shared_setting(&document, n))
        .collect();
    assert_eq!(applied.len(), 2, "{:?}", document.notes);
}
