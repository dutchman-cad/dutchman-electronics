//! Dimension primitives (linear, radial, angular): none of our test boards holds one, so the
//! layout of a dimension record is not known to us yet and is not read. What is checked here is
//! that a board with data in the dimensions stream never loses it silently.

use altium_pcbdoc::Altium;
use board_model::{InputFormat, Severity};
use std::io::{Cursor, Write};

fn board(name: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    Ok(std::fs::read(path)?)
}

fn dimension_notes(out: &board_model::ReadOutcome) -> Vec<&str> {
    out.notes
        .iter()
        .filter(|n| n.message.contains("dimensions"))
        .map(|n| n.message.as_str())
        .collect()
}

/// Every one of our test boards has an empty /Dimensions6/Data stream: no note, no geometry.
#[test]
fn empty_dimension_stream_gives_no_note() -> Result<(), Box<dyn std::error::Error>> {
    let out = Altium.read(&board("small-board.PcbDoc")?)?;
    assert!(dimension_notes(&out).is_empty(), "{:?}", out.notes);
    Ok(())
}

/// Opaque bytes (not a real record: only their count matters) in /Dimensions6/Data are reported
/// as Dropped with that count, and the rest of the board is read as before.
#[test]
fn dimension_stream_data_is_counted_in_a_dropped_note() -> Result<(), Box<dyn std::error::Error>> {
    let original = board("small-board.PcbDoc")?;
    let before = Altium.read(&original)?;
    let mut file = cfb::CompoundFile::open(Cursor::new(original))?;
    file.create_stream("/Dimensions6/Data")?
        .write_all(&[0u8; 37])?;
    file.flush()?;
    let out = Altium.read(&file.into_inner().into_inner())?;
    let notes = dimension_notes(&out);
    assert_eq!(
        notes,
        ["dimensions (37 bytes in /Dimensions6/Data) are not read yet"]
    );
    assert!(out
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("dimensions")));
    assert_eq!(out.board.copper.len(), before.board.copper.len());
    assert_eq!(out.board.outline, before.board.outline);
    Ok(())
}
