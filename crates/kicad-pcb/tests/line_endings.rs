//! A board file reads the same with LF and with CR LF line ends (a checkout on Windows may
//! convert them), and a text file's own line breaks do not change what is read.

#![allow(clippy::unwrap_used)]

use board_model::InputFormat;
use kicad_pcb::KiCad;

/// The text with every line end rewritten, whatever it had before.
fn with_line_ends(bytes: &[u8], end: &str) -> Vec<u8> {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    text.replace("\r\n", "\n").replace('\n', end).into_bytes()
}

fn same_with_either_line_end(name: &str) {
    let bytes = std::fs::read(format!(
        "{}/tests/boards/{name}.kicad_pcb",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let lf = KiCad.read(&with_line_ends(&bytes, "\n")).unwrap();
    let crlf = KiCad.read(&with_line_ends(&bytes, "\r\n")).unwrap();
    assert!(!lf.board.layers.is_empty());
    assert_eq!(lf, crlf, "{name}");
}

#[test]
fn the_empty_outline_board_reads_the_same_with_crlf() {
    same_with_either_line_end("empty-outline");
}

#[test]
fn the_all_features_board_reads_the_same_with_crlf() {
    same_with_either_line_end("k10-all-features");
}
