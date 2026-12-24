//! A board keeps its own colors on the way to KiCad and Circuit JSON, and a reader's default
//! color is not written as if the designer chose it. The boards are our CC0 boards
//! `k10-fab-stackup` (mask blue above and red below, silkscreen white and yellow, ENIG) and
//! `one-blue-mask-resistor` (mask 17, 85, 204 at opacity 0.6; see its README.txt).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{InputFormat, ReadOutcome};
use dutchman_board_core::Budget;
use dutchman_board_model::{Document, Side};
use std::path::Path;

fn read(format: &dyn InputFormat, board: &str) -> ReadOutcome {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(board);
    format.read(&std::fs::read(path).unwrap()).unwrap()
}

fn fab_board() -> ReadOutcome {
    read(
        &kicad_pcb::KiCad,
        "../kicad-pcb/tests/boards/k10-fab-stackup.kicad_pcb",
    )
}

fn neutral(source: &ReadOutcome) -> Document {
    board_neutral::convert(&source.board, &source.notes).unwrap()
}

fn kicad(doc: &Document) -> String {
    let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    String::from_utf8(written.bytes).unwrap()
}

/// The document after a trip through Circuit JSON, and the Circuit JSON.
fn circuit(doc: &Document) -> (Document, String) {
    let written = dutchman_board_format_tscircuit::encode(doc, &Budget::default(), false).unwrap();
    let back = tscircuit_json::CircuitJson.read(&written.bytes).unwrap();
    (neutral(&back), String::from_utf8(written.bytes).unwrap())
}

fn mask(doc: &Document, side: Side) -> (Option<String>, Option<[f64; 4]>) {
    let color = &doc.boards["board"].appearance.solder_mask[&side];
    (color.source.clone(), color.rgba)
}

fn bytes([r, g, b]: [u8; 3], alpha: f64) -> [f64; 4] {
    let part = |v: u8| f64::from(v) / 255.0;
    [part(r), part(g), part(b), alpha]
}

#[test]
fn two_sides_of_two_colors_go_to_kicad_and_back() {
    let source = fab_board();
    let back = kicad_pcb::KiCad
        .read(kicad(&neutral(&source)).as_bytes())
        .unwrap();
    assert_eq!(
        back.board.appearance.color_words,
        source.board.appearance.color_words
    );
    assert_eq!(
        back.board.appearance.finish_names,
        source.board.appearance.finish_names
    );
}

#[test]
fn circuit_json_gets_the_top_colors() {
    let doc = neutral(&fab_board());
    let (back, text) = circuit(&doc);
    // KiCad shows its blue as 18, 119, 189.
    assert!(text.contains("#1277bd"), "{text}");
    let (source, rgba) = mask(&back, Side::Top);
    assert_eq!(source.as_deref(), Some("#1277bd"));
    assert_eq!(rgba, Some(bytes([0x12, 0x77, 0xbd], 1.0)));
}

#[test]
fn a_color_without_a_word_is_written_by_its_numbers() {
    let source = read(
        &altium_pcbdoc::Altium,
        "../altium-pcbdoc/tests/boards/one-blue-mask-resistor.PcbDoc",
    );
    let doc = neutral(&source);
    let (word, rgba) = mask(&doc, Side::Top);
    assert_eq!(word, None);
    let stated = rgba.unwrap();
    for (got, want) in stated.iter().zip(bytes([17, 85, 204], 0.6)) {
        assert!((got - want).abs() <= 0.5 / 255.0);
    }
    let text = kicad(&doc);
    assert!(text.contains("(color \"#1155CC99\")"), "{text}");
    // Altium states them for its 3D view only, and the new file's reader must know.
    let view = |d: &Document| {
        d.notes
            .iter()
            .filter(|n| n.message.contains("3D view"))
            .count()
    };
    assert_eq!(view(&doc), 1);
    // Read back, the word holds the same numbers.
    let back = neutral(&kicad_pcb::KiCad.read(text.as_bytes()).unwrap());
    let (word, rgba) = mask(&back, Side::Bottom);
    assert_eq!(word.as_deref(), Some("#1155CC99"));
    assert_eq!(view(&back), 0);
    assert_eq!(rgba, Some(bytes([17, 85, 204], 153.0 / 255.0)));
}

#[test]
fn a_default_color_is_not_the_designers() {
    let source = read(
        &kicad_pcb::KiCad,
        "../kicad-pcb/tests/boards/k10-fab-stackup.kicad_pcb",
    );
    let mut board = source.board;
    board.appearance.color_words = Default::default();
    let doc = board_neutral::convert(&board, &source.notes).unwrap();
    assert!(doc.boards["board"].appearance.solder_mask.is_empty());
    assert!(doc.boards["board"].appearance.silkscreen.is_empty());
}

#[test]
fn hostile_color_text_stays_one_word() {
    let mut source = fab_board();
    for word in ["\") (net 9 \"x", "#é1234", "#+f+f+f", "\\"] {
        source.board.appearance.color_words.top_solder_mask = Some(word.to_string());
        source.board.appearance.color_words.names_only[0] = true;
        let doc = neutral(&source);
        assert_eq!(mask(&doc, Side::Top), (Some(word.to_string()), None));
        let back = kicad_pcb::KiCad.read(kicad(&doc).as_bytes()).unwrap();
        assert_eq!(
            back.board.appearance.color_words.top_solder_mask.as_deref(),
            Some(word)
        );
        let (again, _) = circuit(&doc);
        assert_eq!(mask(&again, Side::Top).0.as_deref(), Some(word));
    }
}
