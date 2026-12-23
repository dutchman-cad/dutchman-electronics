//! Paste on pads with a hole, from a KiCad board through the neutral document to the KiCad board:
//! our CC0 `k10-one-thru-hole-pads` with paste tokens added in memory. KiCad 10.0.9, run as a
//! program, plotted 1.6 mm paste for pad "1" (1.8 mm round, margin -0.1) on the front, and
//! 2.0 x 1.4 mm on both sides for pad "2".
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::InputFormat;
use dutchman_board_core::Budget;
use dutchman_board_model::{LayerKind, Side};

const LAYERS: &str = r#"(layers "*.Cu" "*.Mask")"#;

#[test]
fn paste_on_a_pad_with_a_hole_reaches_the_document_and_the_kicad_board() {
    let mut text =
        include_str!("../../kicad-pcb/tests/boards/k10-one-thru-hole-pads.kicad_pcb").to_string();
    for (number, with) in [
        (
            "1",
            r#"(layers "*.Cu" "*.Mask" "F.Paste") (solder_paste_margin -0.1)"#,
        ),
        ("2", r#"(layers "*.Cu" "*.Mask" "F.Paste" "B.Paste")"#),
    ] {
        let pad = text.find(&format!(r#"(pad "{number}" thru_hole"#)).unwrap();
        let at = pad + text[pad..].find(LAYERS).unwrap();
        text.replace_range(at..at + LAYERS.len(), with);
    }
    let source = kicad_pcb::KiCad.read(text.as_bytes()).unwrap();
    let doc = board_neutral::convert_read(&source).unwrap();
    let board = &doc.boards["board"];
    // Each pad's margins on the paste layers, by side.
    let mut found: Vec<(String, Vec<(Side, f64)>)> = board
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
        .filter_map(|pad| {
            let mut margins: Vec<(Side, f64)> = pad
                .padstack
                .margins
                .iter()
                .filter(|(id, _)| board.layers[*id].kind == LayerKind::Paste)
                .map(|(id, m)| (board.layers[id].side, m.absolute.unwrap()))
                .collect();
            margins.sort_by_key(|(side, _)| *side);
            (!margins.is_empty()).then(|| (pad.number.clone().unwrap(), margins))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        found,
        [
            ("1".to_string(), vec![(Side::Top, -0.1)]),
            ("2".to_string(), vec![(Side::Top, 0.0), (Side::Bottom, 0.0)]),
        ]
    );
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let back = String::from_utf8(written.bytes).unwrap();
    let again = kicad_pcb::KiCad.read(back.as_bytes()).unwrap().board;
    let mut paste: Vec<_> = again.hole_paste.values().copied().collect();
    paste.sort_by_key(|[_, back]| back.is_some());
    let margin = |p: Option<board_model::PadPaste>| match p {
        Some(board_model::PadPaste::Own(m) | board_model::PadPaste::Rule(m)) => Some(m),
        _ => None,
    };
    let paste: Vec<_> = paste.iter().map(|p| p.map(margin)).collect();
    assert_eq!(paste, [[Some(-0.1), None], [Some(0.0), Some(0.0)]]);
}
