//! The `(version N)` header decides whether a KiCad board is read at all.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unreachable
)]

use board_model::{InputFormat, ReadError, Severity};
use kicad_pcb::KiCad;

fn board_with_header(header: &str) -> String {
    format!("(kicad_pcb {header} (generator \"pcbnew\"))")
}

#[test]
fn missing_version_header_is_an_error() {
    let text = "(kicad_pcb (generator \"pcbnew\"))";
    let err = KiCad.read(text.as_bytes()).unwrap_err();
    assert!(
        matches!(&err, ReadError::Invalid(why) if why == "KiCad board has no version header"),
        "unexpected error: {err}"
    );
}

#[test]
fn duplicate_version_header_is_an_error() {
    let text = board_with_header("(version 20241229) (version 20241229)");
    let err = KiCad.read(text.as_bytes()).unwrap_err();
    assert!(
        matches!(&err, ReadError::Invalid(why) if why == "KiCad board has more than one version header"),
        "unexpected error: {err}"
    );
}

#[test]
fn non_numeric_version_gives_one_dropped_note() {
    let outcome = KiCad
        .read(board_with_header("(version abc)").as_bytes())
        .unwrap();
    assert!(outcome.board.copper.is_empty());
    assert_eq!(outcome.notes.len(), 1);
    assert_eq!(outcome.notes[0].severity, Severity::Dropped);
    assert!(outcome.notes[0]
        .message
        .starts_with("This board's KiCad file version abc is outside what we read"));
}

#[test]
fn version_just_past_kicad_10_gives_one_dropped_note() {
    let outcome = KiCad
        .read(board_with_header("(version 20260207)").as_bytes())
        .unwrap();
    assert!(outcome.board.copper.is_empty());
    assert_eq!(outcome.notes.len(), 1);
    assert_eq!(outcome.notes[0].severity, Severity::Dropped);
    assert!(outcome.notes[0].message.contains("20260207"));
}
